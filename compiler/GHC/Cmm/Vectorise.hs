-- | Vectorise counted loops after Cmm sinking.
module GHC.Cmm.Vectorise (cmmVectorise) where

import GHC.Prelude

import GHC.Cmm
import GHC.Cmm.BlockId (newBlockId)
import GHC.Cmm.Dataflow.Block
import GHC.Cmm.Dataflow.Graph (entryLabel, successors)
import GHC.Cmm.Dataflow.Label
import GHC.Cmm.Utils (ofBlockMap)
import GHC.Types.Unique.DSM

import Control.Monad (foldM, guard)

{- Note [Vectorising byte array sums]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
After sinking, a scalar loop over 32-bit array elements can look like

  test: if (i < n) goto body else goto exit
  body: s = s + I32[(a + header) + (i << 2)]
        i = i + 1
        goto test

Match the entire test and body. Only i and s can change. In particular,
there is no store, call, yield check or other effect between loads.
CmmLoad is an ordinary non-atomic load under the C11 memory model.
See "Memory ordering" in GHC.Cmm.Parser. This also covers plain reads
from a mutable array. Atomic reads use other operations.

Check n >= 64 before comparing i with n - 64 as unsigned. This excludes
negative indices and ensures at least four vectors remain. After each
vector, check i <= n - 16. Thus no index increment can overflow and each
unaligned vector load reads exactly the bytes of 16 scalar loads. For
this prefix, both i < n and i /= n hold on each scalar iteration.

Wrapping 32-bit addition permits reassociation. First sum each lane,
then combine the lanes in a tree and add the scalar seed once. Return
to the original test for the tail. The scalar back edge skips the new
guards, including when the vector loop cannot run.
-}

-- | Add a vector prefix to each eligible loop. The first argument is
-- the byte offset of the array payload in the target profile.
cmmVectorise :: Int -> CmmGraph -> UniqDSM CmmGraph
cmmVectorise header graph =
    ofBlockMap (g_entry graph) <$> foldM visit blocks (toBlockList graph)
  where
    blocks = toBlockMap graph
    preds = mapFromListWith (+)
              [(target, 1 :: Int) | b <- toBlockList graph, target <- successors b]

    -- See Note [Vectorising byte array sums].
    visit :: LabelMap CmmBlock -> CmmBlock -> UniqDSM (LabelMap CmmBlock)
    visit bs (BlockCC (CmmEntry test scope) middle branch)
      | isEmptyBlock middle
      , CmmCondBranch (CmmMachOp cmp [i@(CmmReg idx@(CmmLocal _)),
                                      n@(CmmReg limit@(CmmLocal _))]) yes no _ <- branch
      , cmmEqType (cmmRegType idx) b64
      , cmmEqType (cmmRegType limit) b64
      , idx /= limit
      , Just body <- case cmp of
            MO_S_Lt W64 -> Just yes
            MO_S_Ge W64 -> Just no
            MO_Ne W64   -> Just yes
            MO_Eq W64   -> Just no
            _           -> Nothing
      , body /= g_entry graph
      , Just 1 <- mapLookup body preds
      , Just (BlockCC entry steps (CmmBranch back)) <- mapLookup body blocks
      , back == test
      , [CmmAssign acc@(CmmLocal _) rhs, CmmAssign dst next] <- blockToList steps
      , dst == idx
      , next == CmmRegOff idx 1 || next == CmmMachOp (MO_Add W64) [i, int 1]
      , cmmEqType (cmmRegType acc) b32
      , Just addr <- sumAddress header acc i rhs
      = do
          check <- newBlockId
          start <- newBlockId
          loop <- newBlockId
          finish <- newBlockId
          scalar <- newBlockId
          u <- getUniqueDSM
          let vecTy = cmmVec 16 b32
              vec = CmmLocal (LocalReg u vecTy)
              v = CmmReg vec
              zero = CmmLit (CmmVec (replicate 16 (CmmInt 0 W32)))
              add x = CmmAssign vec (CmmMachOp (MO_V_Add 16 W32) [v, x])
              enough k = CmmMachOp (MO_U_Le W64)
                            [i, CmmMachOp (MO_Sub W64) [n, int k]]
              reduce d = add (CmmMachOp (MO_V_Shuffle 16 W32 (map (`xor` d) [0..15])) [v, v])
              lane = CmmMachOp (MO_V_Extract 16 W32) [v, CmmLit (CmmInt 0 W32)]
              block label stmts = BlockCC (CmmEntry label scope) (blockFromList stmts)
              changed =
                [ block test [] (CmmCondBranch (CmmMachOp (MO_S_Ge W64) [n, int 64])
                                               check scalar Nothing)
                , block check [] (CmmCondBranch (enough 64) start scalar Nothing)
                , block start [CmmAssign vec zero] (CmmBranch loop)
                , block loop [add (CmmLoad addr vecTy Unaligned),
                              CmmAssign idx (CmmRegOff idx 16)]
                             (CmmCondBranch (enough 16) loop finish (Just True))
                , block finish (map reduce [8,4,2,1] ++
                    [CmmAssign acc (CmmMachOp (MO_Add W32) [CmmReg acc, lane])])
                    (CmmBranch scalar)
                , block scalar [] branch
                , BlockCC entry steps (CmmBranch scalar)
                ]
          pure $ foldr (\b -> mapInsert (entryLabel b) b) bs changed
    visit bs _ = pure bs
    int k = CmmLit (CmmInt k W64)

-- | Match one ordinary 32-bit load at the current index, in either
-- operand of a wrapping addition to the accumulator.
sumAddress :: Int -> CmmReg -> CmmExpr -> CmmExpr -> Maybe CmmExpr
sumAddress header acc i (CmmMachOp (MO_Add W32) [x, y]) = do
    CmmLoad addr ty NaturallyAligned <-
        if x == CmmReg acc then Just y
        else if y == CmmReg acc then Just x
        else Nothing
    guard (cmmEqType ty b32)
    CmmMachOp (MO_Add W64) [CmmRegOff base@(CmmLocal _) off,
                            CmmMachOp (MO_Shl W64) [ix, CmmLit (CmmInt 2 W64)]] <- pure addr
    guard (isGcPtrType (cmmRegType base) && off == header && ix == i)
    pure addr
sumAddress _ _ _ _ = Nothing
