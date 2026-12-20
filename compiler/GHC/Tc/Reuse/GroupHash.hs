{-# LANGUAGE PolyKinds #-}
-- | A hash of the renamed source of one definition.
module GHC.Tc.Reuse.GroupHash
  ( SourceGroup(..), sourceGroups
  , hashSourceGroup
  ) where

import GHC.Prelude

import GHC.Data.FastString (FastString)
import GHC.Data.ShortText (ShortText)
import GHC.Hs
import GHC.Iface.Recomp.Binary (fingerprintWriter, putNameLiterally)
import GHC.Tc.Gen.Sig (isCompleteHsSig)
import GHC.Types.Name
import GHC.Types.Name.Env
import GHC.Types.Name.Reader (RdrName)
import GHC.Types.SourceText (SourceText)
import GHC.Types.SrcLoc
import GHC.Types.Unique.DSet (UniqDSet)
import GHC.Types.Unique.FM (UniqFM)
import GHC.Types.Unique.Set (UniqSet)
import GHC.Unit.Module (Module, ModuleName)
import GHC.Utils.Binary (WriteBinHandle, put_)
import GHC.Utils.Fingerprint (Fingerprint)

import Control.Monad (when)
import Data.ByteString (ByteString)
import Data.Data
import Data.IORef
import Data.Maybe (fromMaybe)
import qualified Data.Set as Set

{- Note [The hash of a definition]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
With -freuse-definitions, GHC hashes the renamed binding of a function with its
signature and pragmas. If the hash is equal to the one of the last compilation, the
source says the same. The hash is a walk over the syntax with "Data.Data":

* A global name is its unit, module and spelling. A local name is its spelling and
  the number of its first occurrence in the definition. The spelling counts, because
  an unfolding in the interface has it. A unique never enters the hash, because it
  is another one in each session.
* Locations, exact-print annotations and source text do not count ('ignored'). The
  renamer makes the sets of names from other parts of the syntax, so these do not
  count either.
* The renamer arranges operators by their fixity, so the hash covers fixities.

The walk must not leave out a part that it does not know. So there is no hash if a
type is not in 'ignored' and has no representation in "Data.Data". Then GHC checks
the definition again. A new type in the syntax can only cost a reuse.

The hash has no positions. If the result of a check contains one, for example the
text of a failed match, GHC must add the spans.
-}

-- | A definition whose result GHC can store: a function with a complete signature,
-- alone in its binding group or not, because a signature cuts the group.
data SourceGroup = SourceGroup
  { sg_name :: Name
  , sg_bind :: LHsBind GhcRn
  , sg_sigs :: [LSig GhcRn]   -- ^ Its signature and pragmas, in source order.
  }

-- | The functions of a renamed group that have a complete signature of their own,
-- in the order of the binding groups.
sourceGroups :: HsGroup GhcRn -> [SourceGroup]
sourceGroups group = case hs_valds group of
    XValBindsLR (HsVBG binds sigs) ->
      let sig_env = foldr add emptyNameEnv sigs
          add sig env = foldr (\n e -> extendNameEnv_C (++) e n [sig]) env (sigOwners sig)
          complete (L _ (TypeSig _ _ [_] ty)) = isCompleteHsSig ty
          complete _                          = False
      in [ SourceGroup name bind owned
         | (_, group_binds) <- binds
         , bind@(L _ FunBind{ fun_id = L _ name }) <- group_binds
         , let owned = fromMaybe [] (lookupNameEnv sig_env name)
         , length (filter isTypeSig owned) == 1, any complete owned ]
    ValBinds{} -> []
  where
    isTypeSig (L _ TypeSig{}) = True
    isTypeSig _               = False

-- | The definitions that a signature or pragma names.
sigOwners :: LSig GhcRn -> [Name]
sigOwners (L _ sig) = case sig of
    TypeSig _ _ names _      -> map unLoc names
    InlineSig _ name _       -> [unLoc name]
    SpecSig _ name _ _       -> [unLoc name]
    SpecSigE name _ _ _      -> [name]
    SCCFunSig _ name _       -> [unLoc name]
    TerminatingSig _ name    -> [unLoc name]
    TotalSig _ name          -> [unLoc name]
    PartialSig _ name        -> [unLoc name]
    CoinductiveSig _ name    -> [unLoc name]
    TrustedSig _ name        -> [unLoc name]
    ProgrammaticSig _ name   -> [unLoc name]
    _                        -> []

-- | Hash a definition. 'Nothing' if the walk finds a part that it does not know.
-- See Note [The hash of a definition].
hashSourceGroup :: SourceGroup -> IO (Maybe Fingerprint)
hashSourceGroup (SourceGroup name bind sigs) = do
    locals <- newIORef (0, emptyNameEnv)
    known  <- newIORef True
    hash   <- fingerprintWriter putNameLiterally $ \bh -> do
      walk bh locals known name
      walk bh locals known bind
      walk bh locals known sigs
    complete <- readIORef known
    pure (if complete then Just hash else Nothing)

-- | Write a part of the syntax. The first reference numbers the local names, the
-- second one becomes False at a part that the walk does not know.
walk :: Data a => WriteBinHandle -> IORef (Int, NameEnv Int) -> IORef Bool -> a -> IO ()
walk bh locals known x
    | Just name <- cast x      = put_name name
    | Just occ <- cast x       = put_ bh (occ :: OccName)
    | Just fs <- cast x        = put_ bh (fs :: FastString)
    | Just text <- cast x      = put_ bh (text :: ShortText)
    | Just bytes <- cast x     = put_ bh (bytes :: ByteString)
    | Just mod <- cast x       = put_ bh (mod :: Module)
    | Just mod_name <- cast x  = put_ bh (mod_name :: ModuleName)
    | typeRepTyCon (typeOf x) `Set.member` ignored = pure ()
    | otherwise = case dataTypeRep (dataTypeOf x) of
        AlgRep _ -> do put_ bh (constrIndex (toConstr x))
                       sequence_ (gmapQ (walk bh locals known) x)
        NoRep    -> writeIORef known False
        _        -> put_ bh (showConstr (toConstr x))   -- a number or a character
  where
    put_name name
      | isExternalName name = put_ bh True >> putNameLiterally bh name
      | otherwise = do
          (next, env) <- readIORef locals
          let number = fromMaybe next (lookupNameEnv env name)
          when (number == next) $ writeIORef locals (next + 1, extendNameEnv env name next)
          put_ bh False; put_ bh number; put_ bh (nameOccName name)

-- | The types that do not change the meaning of a definition.
-- See Note [The hash of a definition].
ignored :: Set.Set TyCon
ignored = Set.fromList
    [ con (Proxy :: Proxy SrcSpan), con (Proxy :: Proxy RealSrcSpan), con (Proxy :: Proxy SourceText)
    , con (Proxy :: Proxy EpAnn), con (Proxy :: Proxy EpaLocation'), con (Proxy :: Proxy EpAnnComments)
    , con (Proxy :: Proxy EpToken), con (Proxy :: Proxy EpUniToken), con (Proxy :: Proxy EpLayout)
    , con (Proxy :: Proxy NoEpAnns), con (Proxy :: Proxy DeltaPos), con (Proxy :: Proxy NameAnn)
    , con (Proxy :: Proxy TrailingAnn), con (Proxy :: Proxy AnnList), con (Proxy :: Proxy AnnParen)
    , con (Proxy :: Proxy UniqSet), con (Proxy :: Proxy UniqDSet), con (Proxy :: Proxy (UniqFM Name))
    , con (Proxy :: Proxy RdrName) ]  -- what the user wrote for a resolved name
  where
    con :: Typeable t => Proxy t -> TyCon
    con = typeRepTyCon . typeRep
