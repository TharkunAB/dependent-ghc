{-# LANGUAGE GADTs #-}
{-# LANGUAGE TypeFamilies #-}

-- | Check a whole source binding before preparing native code.
module GHC.Driver.NativeNatTransport.Source
  ( CheckedNativeDefinition
  , checkNativeDefinition
  , checkedNativeSource
  ) where

import GHC.Prelude

import Control.Monad (unless)
import Control.Monad.IO.Class (liftIO)
import Data.IORef (IORef, newIORef, readIORef, writeIORef)
import qualified Data.List.NonEmpty as NE
import Data.Maybe (mapMaybe)
import GHC.Core.DataCon (DataCon)
import GHC.Data.Bag (emptyBag)
import GHC.Driver.Config.Diagnostic (initDiagOpts, initPrintConfig)
import GHC.Driver.Env (HscEnv(hsc_logger, hsc_plugins), hscSetActiveUnitId, hscSetFlags)
import GHC.Driver.Errors (printOrThrowDiagnostics)
import GHC.Driver.Main.Passes (hscParse, hscTypecheckRenameWithDiagnostics)
import GHC.Driver.NativeNatTransport.Proof (checkReflectedProof, explicitBinderNames, proofApplication,
                                           splitLogicalIndices)
import GHC.Driver.Plugins (Plugin(..), PluginWithArgs(..), Plugins(..), StaticPlugin(..),
                           defaultPlugin, hasNonHoleFitPlugins)
import GHC.Driver.Session (GeneralFlag(..), gopt, xopt)
import GHC.Hs
import qualified GHC.LanguageExtensions as LangExt
import GHC.Tc.Gen.Head (isReflectEqName)
import GHC.Tc.Gen.HsType (UserTypeCtxt(FunSigCtxt), tcHsSigType)
import GHC.Tc.Gen.Sig (isCompleteHsSig)
import GHC.Tc.Types (TcGblEnv(..), TcM)
import GHC.Tc.Types.ErrCtxt (ReportRedundantConstraints(NoRRC))
import GHC.Tc.Utils.Monad (TcMPluginHandling(NoTcMPlugins), setGblEnv)
import GHC.Types.Avail (availNames)
import GHC.Types.Id (Id, idName, mkVanillaGlobal)
import GHC.Types.Name (Name)
import GHC.Types.Name.Reader (WithUserRdr(..))
import GHC.Types.SourceFile (HscSource(HsSrcFile))
import GHC.Types.SrcLoc (GenLocated(..), unLoc)
import GHC.Types.TyThing (TyThing(AnId))
import GHC.Types.TypeEnv (extendTypeEnv)
import GHC.Unit.Module (moduleUnit, toUnitId)
import GHC.Unit.Module.Location (ml_hs_file)
import GHC.Unit.Module.ModSummary (ModSummary, ms_hsc_src, ms_hs_hash, ms_hspp_opts, ms_location, ms_mod)
import GHC.Utils.Fingerprint (getFileHash)
import GHC.Utils.Panic (GhcException(ProgramError), throwGhcExceptionIO)

data CheckedBinding = CheckedBinding Id Name (Maybe Name)

-- | A source module whose proof and whole transport binding were checked.
-- The optional pair names the opaque transport and its exported retained proof.
-- The optional constructor is the resolved Refl of a boxed theorem.
data CheckedNativeDefinition = CheckedNativeDefinition ModSummary TcGblEnv (Maybe (Id, Name)) (Maybe DataCon)

-- | The summary and checked environment for the native producer.
checkedNativeSource :: CheckedNativeDefinition -> (ModSummary, TcGblEnv, Maybe (Id, Name), Maybe DataCon)
checkedNativeSource (CheckedNativeDefinition summary tc exported_proof boxed) =
  (summary, tc, exported_proof, boxed)

-- | Certify one ordinary source module without building a transport body in FC.
checkNativeDefinition :: HscEnv -> ModSummary -> IO CheckedNativeDefinition
checkNativeDefinition env summary = do
  let flags = ms_hspp_opts summary
      source_env = hscSetFlags flags (hscSetActiveUnitId (toUnitId (moduleUnit (ms_mod summary))) env)
      deferred = any (`gopt` flags)
        [Opt_DeferTypeErrors, Opt_DeferTypedHoles, Opt_DeferOutOfScopeVariables]
      unsupported = any (`xopt` flags)
        [LangExt.TemplateHaskell, LangExt.TemplateHaskellQuotes, LangExt.QuasiQuotes, LangExt.Strict]
  unless (ms_hsc_src summary == HsSrcFile && not deferred && not unsupported
          && not (hasNonHoleFitPlugins source_env)) $
    reject "expected ordinary source without deferred checks, plugins, TH, or Strict"
  unless (gopt Opt_WriteSelfRecompInfo flags) $
    reject "definition mode requires -fwrite-if-self-recomp"
  source <- maybe (reject "expected the original source path") pure
              (ml_hs_file (ms_location summary))
  parsed <- hscParse source_env summary
  case unLoc (hpm_module parsed) of
    HsModule _ (Just _) (Just _) _ decls
      | all allowed decls -> pure ()
    _ -> reject "expected a named module with one transport and one retained proof"
  binding <- newIORef Nothing
  -- The renamer checks duplicate declarations before invoking this hook.
  -- Keep the hook local to this invocation so no ordinary entry can drop
  -- the transport body without requiring a checked native result.
  let hook = defaultPlugin { renamedResultAction = \_ -> checkBinding binding }
      plugins = hsc_plugins source_env
      registered = StaticPlugin (PluginWithArgs hook []) False
      checking_env = source_env { hsc_plugins = plugins { staticPlugins = registered : staticPlugins plugins } }
  ((tc, _), warnings) <- hscTypecheckRenameWithDiagnostics checking_env summary NoTcMPlugins parsed
  printOrThrowDiagnostics (hsc_logger source_env) (initPrintConfig flags) (initDiagOpts flags) warnings
  result <- readIORef binding
  case result of
    Just (CheckedBinding transport proof boxed_result) -> do
      let exports = concatMap availNames (tcg_exports tc)
          transport_name = idName transport
          both = length exports == 2 && transport_name `elem` exports && proof `elem` exports
      unless (exports == [transport_name] || both) $
        reject "export only the transport or the transport and its retained proof"
      boxed <- either reject pure (checkReflectedProof transport proof boxed_result tc)
      current <- getFileHash source
      unless (current == ms_hs_hash summary) $ reject "source changed during checking"
      -- The transport has no reference to the proof or its evidence. Keep
      -- the ordinary proof bindings only when the module exports the proof.
      pure $ if both
        then CheckedNativeDefinition summary tc (Just (transport, proof)) boxed
        else CheckedNativeDefinition summary (tc { tcg_binds = [], tcg_ev_binds = emptyBag }) Nothing boxed
    Nothing -> reject "expected a checked source definition"
  where
    allowed (L _ (SigD _ TypeSig{})) = True
    allowed (L _ (ValD _ FunBind{})) = True
    allowed _ = False

checkBinding :: IORef (Maybe CheckedBinding) -> TcGblEnv -> HsGroup GhcRn
             -> TcM (TcGblEnv, HsGroup GhcRn)
checkBinding slot tc group = case hs_valds group of
  XValBindsLR (HsVBG groups signatures)
    | length signatures == 2
    , [(owner, transport), (proofName, _)] <- findTransport (concatMap snd groups)
    , [sig] <- signatureOf owner signatures
    , [_] <- signatureOf proofName signatures
    , Just (index : binders) <- explicitBinderNames sig
    , Just (marker, witness, operand, params, result, payload) <- transportUse transport -> do
        baseMarker <- isReflectEqName marker
        unless baseMarker $ liftIO (reject "expected the resolved base reflectEq marker")
        unless (witness == proofName) $ liftIO (reject "expected the exact local proof binding")
        unless (index == operand) $ liftIO (reject "proof argument must name the lexical erased index")
        unless (params == take (length params) binders) $
          liftIO (reject "proof must forward the lexical erased parameters in order")
        boxed <- case payload of
          Just bound -> do
            unless (result == bound) $ liftIO (reject "reflection must return the bound payload")
            pure Nothing
          Nothing -> pure (Just result)
        ty <- setGblEnv tc (tcHsSigType (FunSigCtxt owner NoRRC) sig)
        case splitLogicalIndices ty of
          Just (_, logicalParams, _) | length params /= length logicalParams ->
            liftIO (reject "proof must explicitly forward every logical parameter")
          _ -> pure ()
        let transportId = mkVanillaGlobal owner ty
            keepProof (flag, binds) = case filter (hasOwner proofName) binds of
              [] -> Nothing
              keep -> Just (flag, keep)
            rest = filter (not . signatureNamed owner) signatures
        liftIO (writeIORef slot (Just (CheckedBinding transportId proofName boxed)))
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

transportUse :: MatchGroup GhcRn (LHsExpr GhcRn) -> Maybe (Name, Name, Name, [Name], Name, Maybe Name)
transportUse (MG{mg_alts = L _ [L _ Match{m_pats = L _ pats,
                        m_grhss = GRHSs _ (L _ (GRHS _ [] body) NE.:| []) (L _ EmptyLocalBinds{})}]}) = do
  payload <- case pats of
    [L _ (VarPat _ (L _ name))] -> Just (Just name)
    [] -> Just Nothing
    _ -> Nothing
  HsApp _ application result <- pure (unLoc (stripParensLHsExpr body))
  HsApp _ reflector proof <- pure (unLoc (stripParensLHsExpr application))
  (witness, params, arg) <- proofApplication proof
  marker <- variable reflector
  operand <- case unLoc (stripParensLHsExpr arg) of
    HsEmbTy _ (HsWC _ (L _ (HsTyVar _ NotPromoted (L _ (WithUserRdr _ n))))) -> Just n
    _ -> variable arg
  actualResult <- variable result
  pure (marker, witness, operand, params, actualResult, payload)
  where
    variable expr = case unLoc (stripParensLHsExpr expr) of
      HsVar _ (L _ (WithUserRdr _ name)) -> Just name
      _ -> Nothing
transportUse _ = Nothing

reject :: String -> IO a
reject = throwGhcExceptionIO . ProgramError . ("invalid native reflection definition: " ++)
