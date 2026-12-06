-- | Check how a provider applies one of its function arguments.
module GHC.Tc.Gen.CallbackSubterms
  ( callbackSubtermSummary
  ) where

import GHC.Prelude

import GHC.Core
  ( Alt (..), AltCon (..), Bind (..), CoreExpr, Expr (..), collectArgs
  , isNativeIndexDataAlt, isValArg, mkApps, splitNativeIndexedDataAlt )
import GHC.Core.DataCon
  ( DataCon, dataConExTyCoVars, dataConHasLateEvidence, dataConRepArity
  , dataConTyCon )
import GHC.Core.FVs (exprSomeFreeVars)
import GHC.Core.TyCo.Rep (Type (..))
import GHC.Core.TyCon (TyCon, isAlgTyCon, isClassTyCon, isCoinductiveTyCon, isNewTyCon)
import GHC.Core.Type (coreFullView)
import GHC.Core.Utils (exprType)
import GHC.Types.Totality (CallbackSubtermSummary (..))
import GHC.Types.Var (Id, Var, isCoVar, isId, isTyVar, varType, binderVar)
import GHC.Types.Var.Env
  ( VarEnv, delVarEnvList, extendVarEnv, extendVarEnvList
  , lookupVarEnv, mkVarEnv )
import GHC.Types.Var.Set
  ( VarSet, delVarSetList, elemVarSet, extendVarSet, isEmptyVarSet, unitVarSet )

import Control.Monad (guard)
import Control.Monad.Trans.State.Strict (StateT, execStateT, modify')
import qualified Data.IntSet as IntSet
import Data.Maybe (listToMaybe)

-- | An exact value argument or a proper constructor projection of it.
data Origin = Origin !Int !Bool

-- | Lexical aliases allowed by the check.
data Scope = Scope
  { origins   :: !(VarEnv Origin)
  , callbacks :: !VarSet
  }

-- | A direct call selects one root. Each recursive call restricts which
-- root slots preserve the bound.
data Flow = Flow !(Maybe Int) !(Maybe IntSet.IntSet)

type Check = StateT Flow Maybe

-- | Find a unary callback that is only called on a proper subterm of a
-- specified provider argument, directly or by forwarding to a verified helper
-- returned by @lookupHelper@. The caller must separately check totality and
-- rules before publishing the summary. See Note [Callback subterms].
callbackSubtermSummary
  :: (TyCon -> Bool)
  -> (Id -> Maybe CallbackSubtermSummary)
  -> Id
  -> CoreExpr
  -> Maybe CallbackSubtermSummary
callbackSubtermSummary non_pos lookupHelper self rhs = do
  let (params, body) = collectParams rhs
      slots = zip [0..] params
      arity = length params
  [(callbackSlot, callback)] <- pure
    [ (i, b) | (i, b) <- slots, unaryCallback (varType b) ]
  guard (dataType (exprType body))
  let scope = Scope
        { origins = mkVarEnv
            [ (b, Origin i False) | (i, b) <- slots, dataType (varType b) ]
        , callbacks = unitVarSet callback
        }
  Flow (Just root) forwards <- execStateT (walk arity callbackSlot scope body)
    (Flow Nothing Nothing)
  guard (maybe True (IntSet.member root) forwards)
  pure CallbackSubtermSummary
    { callbackProviderArity = arity
    , callbackValueSlot = callbackSlot
    , callbackRootSlot = root
    }
  where
    dataType ty = case coreFullView ty of
      TyConApp tc _ -> positiveData tc
      _             -> False

    positiveData tc =
      isAlgTyCon tc
        && not (isClassTyCon tc || isNewTyCon tc || isCoinductiveTyCon tc || non_pos tc)

    unaryCallback ty = case coreFullView ty of
      ForAllTy _ b t | isTyVar (binderVar b) -> unaryCallback t
      FunTy { ft_res = t }                  -> dataType t
      DepFunTy _ _ t                        -> dataType t
      _                                     -> False

    walk :: Int -> Int -> Scope -> CoreExpr -> Check ()
    walk arity callbackSlot env expr = case expr of
      App {} -> case collectArgs expr of
        (fun, args)
          | Var v <- stripTicks fun
          , v `elemVarSet` callbacks env ->
              case filter isValArg args of
                [arg] | Just (Origin i True) <- getOrigin env arg ->
                  modify' (recordRoot i)
                _ -> fail "callback application"
          | Var v <- stripTicks fun
          , v == self -> do
              let actuals = filter isValArg args
              guard (length actuals == arity)
              case splitAt callbackSlot actuals of
                (before, arg : after) | isCallback env arg -> do
                  mapM_ (walk arity callbackSlot env) (before ++ after)
                  let passing = IntSet.fromDistinctAscList
                        [ i | (i, arg') <- zip [0..] actuals
                            , Just (Origin j _) <- [getOrigin env arg']
                            , i == j ]
                  modify' (recordForward passing)
                _ -> fail "callback forwarding"
          | Var v <- stripTicks fun
          , Just (CallbackSubtermSummary h_arity h_cb h_root) <- lookupHelper v
          , let actuals = filter isValArg args
          , length actuals == h_arity
          , Just cb_arg <- listToMaybe (drop h_cb actuals)
          , isCallback env cb_arg ->
              case listToMaybe (drop h_root actuals) of
                Just root_arg | Just (Origin j _) <- getOrigin env root_arg -> do
                  mapM_ (walk arity callbackSlot env)
                    [ a | (k, a) <- zip [0 :: Int ..] actuals, k /= h_cb ]
                  modify' (recordRoot j)
                _ -> fail "helper callback forwarding"
          | Lam b body <- stripTicks fun
          , arg : rest <- args ->
              bindArg arity callbackSlot env b arg (mkApps body rest)
          | otherwise -> walk arity callbackSlot env fun
                         >> mapM_ (walk arity callbackSlot env) args
      Var v -> guard (v /= self && not (v `elemVarSet` callbacks env))
      Lam {} -> noCapture env expr
      Let (NonRec b r) body -> bindArg arity callbackSlot env b r body
      Let (Rec pairs) body -> do
        let env' = forget (map fst pairs) env
        mapM_ (noCapture env' . snd) pairs
        walk arity callbackSlot env' body
      Case scrut b _ alts -> do
        walk arity callbackSlot env scrut
        let mb_origin = getOrigin env scrut
        mapM_ (walkAlt arity callbackSlot env b mb_origin) alts
      -- A result cast does not move an application or change its operands.
      -- Casts do not transport aliases or justify a projection.
      Cast inner _ -> walk arity callbackSlot env inner
      Tick _ inner -> walk arity callbackSlot env inner
      Pack _ _ inner -> walk arity callbackSlot env inner
      Unpack tv v pkg body -> do
        walk arity callbackSlot env pkg
        walk arity callbackSlot (forget [tv, v] env) body
      Lit {}      -> pure ()
      Type {}     -> pure ()
      Coercion {} -> pure ()

    bindArg arity callbackSlot env b arg body
      | isId b, isCallback env arg
      = walk arity callbackSlot
          (env' { callbacks = extendVarSet (callbacks env') b }) body
      | isId b, Just root <- getOrigin env arg
      = walk arity callbackSlot
          (env' { origins = extendVarEnv (origins env') b root }) body
      | otherwise
      = walk arity callbackSlot env arg >> walk arity callbackSlot env' body
      where
        env' = forget [b] env

    walkAlt arity callbackSlot env b mb_origin (Alt con fields body) =
      walk arity callbackSlot (env' { origins = extendVarEnvList (origins env') aliases }) body
      where
        env' = forget (b : fields) env
        aliases = case mb_origin of
          Just root@(Origin i _) ->
            (b, root) : case con of
              DataAlt dc | positiveData (dataConTyCon dc) ->
                [ (field, Origin i True) | field <- valueFields dc fields ]
              _ -> []
          Nothing -> []

    noCapture env expr =
      guard (isEmptyVarSet (exprSomeFreeVars special expr))
      where
        special v = v == self || v `elemVarSet` callbacks env

-- | Combine direct sites. A conflicting root cannot survive the check.
recordRoot :: Int -> Flow -> Flow
recordRoot root (Flow selected forwards) =
  Flow (Just root) $ case selected of
    Just other | root /= other -> Just IntSet.empty
    _                          -> forwards

-- | Intersect the root slots that all self calls preserve.
recordForward :: IntSet.IntSet -> Flow -> Flow
recordForward passing (Flow root forwards) =
  Flow root (Just (maybe passing (IntSet.intersection passing) forwards))

-- | The runtime slots of the entry point. A cast on the entry itself
-- does not establish a calling convention for the packet.
collectParams :: CoreExpr -> ([Id], CoreExpr)
collectParams rhs = case stripTicks rhs of
  Lam b body ->
    let (params, rest) = collectParams body
    in (if isId b then b : params else params, rest)
  body -> ([], body)

-- | Does this expression name the exact callback, possibly at type arguments?
isCallback :: Scope -> CoreExpr -> Bool
isCallback env expr = case collectArgs (stripTicks expr) of
  (fun, args) | Var v <- stripTicks fun ->
    v `elemVarSet` callbacks env && not (any isValArg args)
  _ -> False

-- | Look up a value argument alias without changing its representation.
getOrigin :: Scope -> CoreExpr -> Maybe Origin
getOrigin env expr = case stripTicks expr of
  Var v -> lookupVarEnv (origins env) v
  _     -> Nothing

-- | Drop source ticks without looking through casts.
stripTicks :: CoreExpr -> CoreExpr
stripTicks (Tick _ inner) = stripTicks inner
stripTicks expr          = expr

-- | Clear bindings before entering the scope of new Core binders.
forget :: [Var] -> Scope -> Scope
forget bs env = Scope (delVarEnvList (origins env) bs) (delVarSetList (callbacks env) bs)

-- | Match the runtime fields of an ordinary or native constructor case.
valueFields :: DataCon -> [Var] -> [Id]
valueFields dc fields
  | dataConHasLateEvidence dc = []
  | length rep_fields == dataConRepArity dc
  = [ v | v <- rep_fields, isId v, not (isCoVar v) ]
  | otherwise = []
  where
    rep_fields = drop (length (dataConExTyCoVars dc)) ordinary_fields
    ordinary_fields
      | Just (ordinary, cv) <- splitNativeIndexedDataAlt dc fields
      , isCoVar cv = ordinary
      | isNativeIndexDataAlt dc fields
      , (ordinary, [cv]) <- splitAt (dataConRepArity dc) fields
      , isCoVar cv = ordinary
      | otherwise = fields

{- Note [Callback subterms]
~~~~~~~~~~~~~~~~~~~~~~~~~~
A provider is total relative to its callback. Its totality verdict does not
say which values the callback receives. A provider with a summary can pass
a recursive callback on behalf of a client. The client must still check
size change for that call and check the other arguments.

The direct calls select one provider parameter. Each call passes a proper
constructor subterm of that parameter, or forwards the callback to a verified
helper whose summary guarantees proper subterms of its own root argument when
passed that parameter or one of its subterms. Each self call forwards the same
callback and passes that parameter unchanged or passes one of its subterms.
By induction on forwarding, every direct callback call is proper relative
to the original parameter. The provider's ordinary termination check
remains necessary. A provider with no direct or helper-forwarded call has no
summary.

We track aliases through non-recursive lets, case binders, and immediate
beta redexes. We accept calls under lazy constructor fields and let
bindings because the bound covers each application whenever it runs.
Passing the callback value itself to an opaque function would allow that
function to choose an unrelated argument. We also reject captures by
unapplied lambdas and recursive local bindings.
-}
