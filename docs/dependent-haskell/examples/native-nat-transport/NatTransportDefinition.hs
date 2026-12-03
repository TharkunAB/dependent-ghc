{-# LANGUAGE GADTs #-}
{-# LANGUAGE TypeFamilies #-}

-- | Check the complete source binding admitted by the standalone producer.
module NatTransportDefinition (compileDefinition) where

import Control.Monad (unless)
import Control.Monad.Catch (finally)
import Control.Monad.IO.Class (liftIO)
import Data.IORef (IORef, newIORef, readIORef, writeIORef)
import qualified Data.List.NonEmpty as NE
import Data.Maybe (mapMaybe)
import qualified GHC
import GHC.Data.Bag (emptyBag)
import GHC.Driver.Env (HscEnv(hsc_plugins), hscSetFlags)
import GHC.Driver.NativeNatTransport (hscCompileVerifiedNativeNatDefinition)
import GHC.Driver.Plugins (Plugin(..), PluginWithArgs(..), Plugins(..), StaticPlugin(..),
                           defaultPlugin, hasNonHoleFitPlugins)
import GHC.Driver.Session (xopt)
import GHC.Hs
import qualified GHC.LanguageExtensions as LangExt
import GHC.Tc.Gen.Head (isReflectEqName)
import GHC.Tc.Gen.HsType (UserTypeCtxt(FunSigCtxt), tcHsSigType)
import GHC.Tc.Gen.Sig (isCompleteHsSig)
import GHC.Tc.Types (TcGblEnv(..), TcM)
import GHC.Tc.Types.ErrCtxt (ReportRedundantConstraints(NoRRC))
import GHC.Tc.Utils.Monad (setGblEnv)
import GHC.Types.Avail (availNames)
import GHC.Types.Id (idName, mkVanillaGlobal)
import GHC.Types.Name (Name)
import GHC.Types.Name.Reader (WithUserRdr(..))
import GHC.Types.SourceFile (HscSource(HsSrcFile))
import GHC.Types.SrcLoc (GenLocated(..), unLoc)
import GHC.Types.TyThing (TyThing(AnId))
import GHC.Types.TypeEnv (extendTypeEnv)
import GHC.Unit.Module.Location (ml_hs_file)
import GHC.Unit.Module.ModSummary (ModSummary, ms_hsc_src, ms_hs_hash, ms_hspp_opts, ms_location)
import GHC.Utils.Fingerprint (getFileHash)
import GHC.Utils.Panic (GhcException(ProgramError), throwGhcExceptionIO)
import NatTransportProof (checkReflectedProof)

data CheckedBinding = CheckedBinding GHC.Id Name

-- | Certify the selected ordinary source binding without building a body in FC.
compileDefinition :: HscEnv -> ModSummary -> FilePath -> GHC.Ghc (FilePath, FilePath)
compileDefinition env summary output = do
  let flags = ms_hspp_opts summary
      source_env = hscSetFlags flags env
      deferred = any (`GHC.gopt` flags)
        [GHC.Opt_DeferTypeErrors, GHC.Opt_DeferTypedHoles, GHC.Opt_DeferOutOfScopeVariables]
      unsupported = any (`xopt` flags)
        [LangExt.TemplateHaskell, LangExt.TemplateHaskellQuotes, LangExt.QuasiQuotes, LangExt.Strict]
  unless (ms_hsc_src summary == HsSrcFile && not deferred && not unsupported
          && not (hasNonHoleFitPlugins source_env)) $
    liftIO (reject "expected ordinary source without deferred checks, plugins, TH, or Strict")
  unless (GHC.gopt GHC.Opt_WriteSelfRecompInfo flags) $
    liftIO (reject "definition mode requires -fwrite-if-self-recomp")
  source <- maybe (liftIO (reject "expected the original source path")) pure
              (ml_hs_file (ms_location summary))
  parsed <- GHC.parseModule summary
  case unLoc (GHC.parsedSource parsed) of
    HsModule _ (Just _) (Just _) _ decls
      | length decls == 4 && all allowed decls -> pure ()
    _ -> liftIO (reject "expected a named module with one transport and one private proof")
  binding <- liftIO (newIORef Nothing)
  let hook = defaultPlugin { renamedResultAction = \_ -> checkBinding binding }
      plugins = hsc_plugins source_env
      registered = StaticPlugin (PluginWithArgs hook []) False
  GHC.setSession source_env { hsc_plugins = plugins { staticPlugins = registered : staticPlugins plugins } }
  checked <- GHC.typecheckModule GHC.NoTcMPlugins parsed `finally` GHC.setSession env
  let (tc, _) = GHC.tm_internals_ checked
  liftIO $ do
    result <- readIORef binding
    case result of
      Just (CheckedBinding transport proof) -> do
        unless (concatMap availNames (tcg_exports tc) == [idName transport]) $
          reject "the transport must be the sole export"
        either reject pure (checkReflectedProof transport proof checked)
        current <- getFileHash source
        unless (current == ms_hs_hash summary) $ reject "source changed during checking"
        -- The only other source binding is the checked private proof. The
        -- compiled transport has no reference to that binding or its evidence.
        let certified = tc { tcg_binds = [], tcg_ev_binds = emptyBag }
        hscCompileVerifiedNativeNatDefinition source_env summary certified output
      Nothing -> reject "expected a checked source definition"
  where
    allowed (L _ (SigD _ TypeSig{})) = True
    allowed (L _ (ValD _ FunBind{})) = True
    allowed _ = False

checkBinding :: IORef (Maybe CheckedBinding) -> TcGblEnv -> HsGroup GhcRn
             -> TcM (TcGblEnv, HsGroup GhcRn)
checkBinding slot tc group = case hs_valds group of
  XValBindsLR (HsVBG groups signatures)
    | [(owner, transport), (proofName, _)] <- findTransport (concatMap snd groups)
    , [sig] <- signatureOf owner signatures
    , [_] <- signatureOf proofName signatures
    , Just index <- firstBinder sig
    , Just (marker, witness, operand, actualPayload, boundPayload) <- transportUse transport -> do
        baseMarker <- isReflectEqName marker
        unless baseMarker $ liftIO (reject "expected the resolved base reflectEq marker")
        unless (witness == proofName) $ liftIO (reject "expected the exact local proof binding")
        unless (index == operand) $ liftIO (reject "proof argument must name the lexical erased index")
        unless (actualPayload == boundPayload) $ liftIO (reject "reflection must return the bound payload")
        ty <- setGblEnv tc (tcHsSigType (FunSigCtxt owner NoRRC) sig)
        let transportId = mkVanillaGlobal owner ty
            keepProof (flag, binds) = case filter (hasOwner proofName) binds of
              [] -> Nothing
              keep -> Just (flag, keep)
            rest = filter (not . signatureNamed owner) signatures
        liftIO (writeIORef slot (Just (CheckedBinding transportId proofName)))
        pure (tc { tcg_type_env = extendTypeEnv (tcg_type_env tc) (AnId transportId) },
              group { hs_valds = XValBindsLR (HsVBG (mapMaybe keepProof groups) rest) })
  _ -> liftIO (reject "expected a whole reflectEq binding with a complete signature")
  where
    findTransport [L _ FunBind{fun_id = L _ n, fun_matches = nBody},
                   L _ FunBind{fun_id = L _ m, fun_matches = mBody}]
      | Just _ <- transportUse nBody = [(n, nBody), (m, mBody)]
      | Just _ <- transportUse mBody = [(m, mBody), (n, nBody)]
    findTransport _ = []

    hasOwner n (L _ FunBind{fun_id = L _ m}) = n == m
    hasOwner _ _ = False

    signatureNamed n (L _ (TypeSig _ [] [L _ m] _)) = n == m
    signatureNamed _ _ = False

    signatureOf n signatures =
      [ sig | L _ (TypeSig _ [] [L _ m] wc@(HsWC _ sig)) <- signatures, n == m, isCompleteHsSig wc ]

    firstBinder (L _ (HsSig _ HsOuterExplicit{hso_bndrs =
      L _ HsTvb{tvb_var = HsBndrVar _ (L _ n)} : _} _)) = Just n
    firstBinder _ = Nothing

transportUse :: MatchGroup GhcRn (LHsExpr GhcRn) -> Maybe (Name, Name, Name, Name, Name)
transportUse (MG{mg_alts = L _ [L _ Match{m_pats = L _ [L _ (VarPat _ (L _ payload))],
                        m_grhss = GRHSs _ (L _ (GRHS _ [] body) NE.:| []) (L _ EmptyLocalBinds{})}]}) = do
  HsApp _ application result <- pure (unLoc (stripParensLHsExpr body))
  HsApp _ reflector proof <- pure (unLoc (stripParensLHsExpr application))
  HsApp _ function arg <- pure (unLoc (stripParensLHsExpr proof))
  marker <- variable reflector
  witness <- variable function
  operand <- case unLoc (stripParensLHsExpr arg) of
    HsEmbTy _ (HsWC _ (L _ (HsTyVar _ NotPromoted (L _ (WithUserRdr _ n))))) -> Just n
    _ -> variable arg
  actualPayload <- variable result
  pure (marker, witness, operand, actualPayload, payload)
  where
    variable expr = case unLoc (stripParensLHsExpr expr) of
      HsVar _ (L _ (WithUserRdr _ name)) -> Just name
      _ -> Nothing
transportUse _ = Nothing

reject :: String -> IO a
reject = throwGhcExceptionIO . ProgramError . ("invalid native reflection definition: " ++)
