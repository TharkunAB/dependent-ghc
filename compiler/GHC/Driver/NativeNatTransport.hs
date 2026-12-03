-- | A body-free native entry for the checked unary Nat transport fragment.
module GHC.Driver.NativeNatTransport
  ( hscGenNativeNatTransportHardCode
  , hscCompileNativeNatTransport
  , hscCompileVerifiedNativeNatDefinition
  ) where

import GHC.Prelude

import GHC.Builtin.WiredIn.Types (liftedTypeKind, manyDataConTy, unmatchableDataConTy)
import GHC.Core (bindersOfBinds)
import GHC.Core.Coercion (Role(..), coercionKind, coercionRole, mkNomReflCo, mkSymCo, mkTransCo)
import GHC.Core.Coercion.Axiom (ClosedTyFam(..))
import GHC.Core.DataCon (dataConFullSig, promoteDataCon)
import GHC.Core.FamInstEnv (emptyFamInstEnvs, reduceTyFamApp_maybe)
import GHC.Core.Lint (LintConfig, lintCoercion_InScope)
import GHC.Core.Reduction (Reduction(..))
import GHC.Core.TyCo.Compare (eqType)
import GHC.Core.TyCo.FVs (tyCoVarsOfCo)
import GHC.Core.TyCo.Rep (Type(..), scaledThing)
import GHC.Core.TyCon
import GHC.Core.Type (isNativeClosedIndexType, mkTyConApp, mkTyConTy,
                      mkTyVarTy, mkVisFunTyManyM, mkVisFunTyManyU, splitFunTy_maybe, typeKind)
import GHC.Data.Bag (isEmptyBag)
import GHC.Data.FastString (fsLit)
import GHC.Data.OsPath (unsafeEncodeUtf)
import GHC.Data.Pair (Pair(..))
import GHC.Driver.Backend (DefunctionalizedCodeOutput(NcgCodeOutput), backendCodeOutput)
import GHC.Driver.Config.Core.Lint (initLintConfig)
import GHC.Driver.Config.Stg.Pipeline (initStgPipelineOpts)
import GHC.Driver.Env
import GHC.Driver.Hooks (stgToCmmHook, cmmToRawCmmHook)
import GHC.Driver.Main.Compile (hscGenHardCode, hscMaybeWriteIface)
import GHC.Driver.Main.Passes (hscDesugar, hscTidy)
import GHC.Driver.Phases (Phase(As), StopPhase(NoStop))
import GHC.Driver.Pipeline.Execute (runAsPhase)
import GHC.Driver.Pipeline.Monad (PipeEnv(..), PipelineOutput(SpecificFile))
import GHC.Driver.Plugins (hasActiveLatePlugins, hasNonHoleFitPlugins)
import GHC.Driver.Session
import GHC.Iface.Make (mkFullIface, mkPartialIface)
import GHC.Stg.Pipeline (stg2stg)
import GHC.Stg.Syntax
import qualified GHC.StgToCmm as Native
import GHC.StgToCmm.Config (stgToCmmThisModule)
import GHC.Tc.Types (TcGblEnv(..))
import GHC.Types.Avail (availNames)
import GHC.Types.Basic (Levity(Lifted))
import GHC.Types.CostCentre (dontCareCCS)
import GHC.Types.ForeignStubs (CHeader(..), CStub(..), ForeignStubs(..))
import GHC.Types.Id (idName, idType, mkExportedVanillaId, mkGlobalId, mkLocalId)
import GHC.Types.Id.Info (IdDetails(WithheldBodyId), vanillaIdInfo)
import GHC.Types.Name (mkSystemVarName, nameModule_maybe)
import GHC.Types.RepType (PrimRep(BoxedRep), typePrimRep_maybe)
import GHC.Types.SourceFile (HscSource(HsBootFile, HsSrcFile))
import GHC.Types.TyThing (TyThing(AnId))
import GHC.Types.TypeEnv (extendTypeEnv, lookupTypeEnv)
import GHC.Types.Unique (UniqueTag(StgTag))
import GHC.Types.Unique.Supply (uniqFromTag)
import GHC.Types.Var
import GHC.Types.Var.Env (mkInScopeSet)
import GHC.Types.Var.Set (isEmptyDVarSet, mkVarSet, subVarSet)
import GHC.Unit.Home (mkHomeModule)
import GHC.Unit.Module (Module, moduleName, moduleNameSlashes)
import GHC.Unit.Module.Location (ModLocation(ml_hi_file_ospath, ml_obj_file_ospath))
import GHC.Unit.Module.ModDetails (ModDetails(..))
import GHC.Unit.Module.ModGuts (CgGuts(..), ModGuts(mg_binds, mg_hsc_src, mg_rules))
import GHC.Unit.Module.ModSummary (ModSummary(..), ms_hsc_src)
import GHC.Utils.Panic (GhcException(ProgramError), throwGhcExceptionIO)
import GHC.Utils.Outputable (PprStyle(PprCode), isEmpty)
import GHC.Utils.TmpFs (TempDir(TempDir), initTmpFs, withTempDirectory)

import Control.Exception (bracket_, mask)
import Control.Monad (unless, void)
import Control.Monad.IO.Class (liftIO)
import Data.IORef (newIORef, readIORef, writeIORef)
import Data.Maybe (isNothing)
import System.Directory (createDirectory, createDirectoryIfMissing, doesFileExist,
                         doesPathExist, removeDirectory, removeFile, renameDirectory, renameFile)
import System.FilePath ((</>), (<.>), dropTrailingPathSeparator, takeDirectory, takeFileName)
import System.IO.Error (tryIOError)

-- | A decoded unary Nat domain and its two promoted constructors.
data NatShape = NatShape Type TyCon TyCon

-- | A saturated endomorphism with one Nat argument hole.
data NatEndo = NatIdentity | NatFamily TyCon [Type] [Type]

-- | The implementation types of a validated opaque declaration.
data NatEntry = NatEntry Id Type Type

{- Note [Body-free native Nat transport]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
The public Id fixes the source and result types at the same lexical Nat
index. Only a source-shape check and independent nominal family premise
checks can construct NatEntry. Do not model this with an ordinary Core
identity at the declared type. Its two indexed fiber types may remain
distinct in FC.

The explicit native entry handles a single declaration with no ordinary
bindings. It installs the checked STG binding after ordinary CoreToStg.
The lexical Nat index and the premise coercions occupy no runtime slots.
The STG passes can use the producer's optimization settings. Recheck the
exact one-argument, capture-free entry before passing it to the native
backend.

The native driver writes directly to its output path. Stage the assembly
and backend temporary files beside the destination. Publish the assembly
with one rename after code generation has returned and all checks pass.
This also permits concurrent calls to stage separate files.

The paired API accepts one checked, signature-only module. Use its normal
dependency data with the exact checked Id and native implementation.
Add the Id after Core Tidy, so no fictitious Core body can contribute
optimizer metadata. Assemble before writing the normal interface. Publish
both files with one directory rename. This path does not change ordinary
compilation and cannot replace an existing destination directory.
-}

-- | Generate native assembly for one verified body-free declaration.
-- Only this explicit API entry installs the private code generation hook.
hscGenNativeNatTransportHardCode
  :: HscEnv -> CgGuts -> ModLocation -> FilePath -> Id
  -> IO FilePath
hscGenNativeNatTransportHardCode env guts location output declaration = do
  entry <- checkNativeEntry env guts declaration
  emitNativeEntry env guts location output entry

-- | Publish the normal interface and native object for one checked declaration.
-- The summary, typechecked module and home environment must have the same
-- dependency snapshot. The destination directory must be unused. Return the
-- interface path followed by the object path.
hscCompileNativeNatTransport
  :: HscEnv -> ModSummary -> TcGblEnv -> FilePath -> IO (FilePath, FilePath)
hscCompileNativeNatTransport = compileNativeNatTransport HsBootFile

-- | Publish the actual source module after a checked frontend has verified
-- its transport definition and removed its private proof from the runtime
-- bindings. The environment and summary retain the original source usage.
hscCompileVerifiedNativeNatDefinition
  :: HscEnv -> ModSummary -> TcGblEnv -> FilePath -> IO (FilePath, FilePath)
hscCompileVerifiedNativeNatDefinition = compileNativeNatTransport HsSrcFile

compileNativeNatTransport
  :: HscSource -> HscEnv -> ModSummary -> TcGblEnv -> FilePath -> IO (FilePath, FilePath)
compileNativeNatTransport expected_source env summary tc requested = do
  let modl = ms_mod summary
      source_flags = ms_hspp_opts summary
      dflags = hsc_dflags env
  used_th <- readIORef (tcg_th_used tc)
  runCheck "expected a checked module with no runtime bindings" $
    ms_hsc_src summary == expected_source && tcg_src tc == expected_source && tcg_mod tc == modl
      && maybe False (\home -> mkHomeModule home (moduleName modl) == modl) (hsc_home_unit_maybe env)
      && not used_th && not (any (`gopt` source_flags) deferredFlags)
      && null (tcg_binds tc) && null (tcg_tcs tc) && null (tcg_insts tc)
      && null (tcg_fam_insts tc) && null (tcg_rules tc) && null (tcg_fords tc)
      && not (hasNonHoleFitPlugins (hscSetFlags source_flags env))
  decl <- case concatMap availNames (tcg_exports tc) of
    [name] | Just (AnId i) <- lookupTypeEnv (tcg_type_env tc) name -> pure i
    _ -> failNat "expected exactly one exported value declaration"
  let output = dropTrailingPathSeparator requested
      lock = output <.> "lock"
      base = moduleNameSlashes (moduleName modl)
  runCheck "destination must be unused" . not =<< doesPathExist output
  bracket_ (createDirectory lock) (void (tryIOError (removeDirectory lock))) $ do
    runCheck "destination must be unused" . not =<< doesPathExist output
    guts <- hscDesugar (hscSetFlags source_flags env) summary tc
    runCheck "unexpected bindings or rules in native module" $
      null (bindersOfBinds (mg_binds guts)) && null (mg_rules guts)
    -- The desugarer groups even an empty value program as Rec [].
    let normal_guts = guts { mg_hsc_src = HsSrcFile, mg_binds = [] }
    (cg, details) <- hscTidy env normal_guts
    checked@(NatEntry entry _ _) <- checkNativeEntry env cg decl
    runCheck "duplicate native declaration after Tidy" $
      isNothing (lookupTypeEnv (md_types details) (idName entry))
    let opaque = mkGlobalId WithheldBodyId (idName entry) (idType entry) vanillaIdInfo
        public = details { md_types = extendTypeEnv (md_types details) (AnId opaque) }
    mask $ \restore -> withTempDirectory (takeDirectory output) ".ghc-nat-module." $ \dir -> do
      let assembly = dir </> base <.> "s"
          iface = dir </> base <.> "hi"
          object = dir </> base <.> "o"
          location = (ms_location summary) { ml_hi_file_ospath = unsafeEncodeUtf iface
                                          , ml_obj_file_ospath = unsafeEncodeUtf object }
          pipe = PipeEnv NoStop assembly (dir </> base) "s" (As False) SpecificFile
      restore $ do
        createDirectoryIfMissing True (takeDirectory assembly)
        _ <- emitNativeEntry env cg location assembly checked
        assembled <- runAsPhase False pipe (hscSetFlags (dflags { outputFile_ = Just object }) env)
                       (Just location) assembly
        runCheck "expected the staged native object" (assembled == object)
        removeFile assembly
        partial <- mkPartialIface env [] public summary (tcg_import_decls tc) normal_guts
        full <- mkFullIface env partial Nothing Nothing NoStubs []
        hscMaybeWriteIface (hsc_logger env) dflags False full Nothing location
        complete <- traverse doesFileExist [object, iface]
        runCheck "incomplete native object and interface" (and complete)
      runCheck "destination must be unused" . not =<< doesPathExist output
      renameDirectory dir output
      pure (output </> base <.> "hi", output </> base <.> "o")

checkNativeEntry :: HscEnv -> CgGuts -> Id -> IO NatEntry
checkNativeEntry env guts declaration = do
  let dflags = hsc_dflags env
      modl = cg_module guts
      hooks = hsc_hooks env
      empty_source = null (cg_binds guts) && null (cg_tycons guts)
        && null (cg_ccs guts) && null (cg_foreign_files guts)
        && null (cg_spt_entries guts) && isNothing (cg_modBreaks guts)
      empty_stubs = case cg_foreign guts of
        NoStubs -> True
        -- Desugaring a module can append an empty initialization stub.
        ForeignStubs (CHeader h) (CStub c [] []) ->
          let context = initSDocContext dflags PprCode
          in isEmpty context h && isEmpty context c
        _ -> False
      using_ncg = case backendCodeOutput (backend dflags) of
        Just NcgCodeOutput -> True
        _ -> False
      safe_flags = using_ncg
        && ways dflags == mempty
        && not (any (`gopt` dflags)
             (deferredFlags ++ [ Opt_Hpc, Opt_InfoTableMap, Opt_WriteIfSimplifiedCore
                               , Opt_ByteCode, Opt_ByteCodeAndObjectCode, Opt_BuildDynamicToo ]))
  runCheck "unsupported producer mode" $
    safe_flags && not (hasActiveLatePlugins env)
      && isNothing (stgToCmmHook hooks) && isNothing (cmmToRawCmmHook hooks)
  runCheck "unexpected ordinary native module contents" (empty_source && empty_stubs)
  either failNat pure (checkEntry (initLintConfig dflags []) dflags modl declaration)

deferredFlags :: [GeneralFlag]
deferredFlags = [Opt_DeferTypeErrors, Opt_DeferTypedHoles, Opt_DeferOutOfScopeVariables]

emitNativeEntry :: HscEnv -> CgGuts -> ModLocation -> FilePath -> NatEntry -> IO FilePath
emitNativeEntry env guts location output entry = do
  let modl = cg_module guts
      hooks = hsc_hooks env
      flags = gopt_set (gopt_set (hsc_dflags env) Opt_DoStgLinting) Opt_DoCmmLinting
  stg <- prepareEntry env flags modl entry
  mask $ \restore -> withTempDirectory (takeDirectory output) ".ghc-nat-transport." $ \dir -> do
    let staged = dir </> takeFileName output
    restore $ do
      consumed <- newIORef False
      tmpfs <- initTmpFs
      let emit cfg provenance tycons ccs bindings = do
            liftIO $ do
              used <- readIORef consumed
              runCheck "native emitter received unexpected bindings or module"
                (not used && stgToCmmThisModule cfg == modl && null bindings && null tycons)
              writeIORef consumed True
            fst <$> Native.codeGen (hsc_logger env) tmpfs cfg provenance tycons ccs [stg]
          staged_flags = flags { tmpDir = TempDir dir, stubDir = Just dir }
          configured = (hscSetFlags staged_flags env)
            { hsc_hooks = hooks { stgToCmmHook = Just emit }, hsc_tmpfs = tmpfs }
      (generated, stubs, foreign_files, _, _) <- hscGenHardCode configured guts location staged
      readIORef consumed >>= runCheck "checked native emitter did not run"
      runCheck "unexpected native output" (generated == staged && isNothing stubs && null foreign_files)
    renameFile staged output
    pure output

runCheck :: String -> Bool -> IO ()
runCheck message ok = unless ok (failNat message)

failNat :: String -> IO a
failNat = throwGhcExceptionIO . ProgramError . ("Invalid native Nat declaration: " ++)

checkEntry :: LintConfig -> DynFlags -> Module -> Id -> Either String NatEntry
checkEntry lint flags modl decl = do
  require "expected an external declaration in this module"
    (isNonCoVarId decl && nameModule_maybe (idName decl) == Just modl)
  (n, a, arrow) <- case idType decl of
    ForAllTy mn (Bndr n nf) (ForAllTy ma (Bndr a af) body)
      | mn `eqType` unmatchableDataConTy, ma `eqType` unmatchableDataConTy
      , binderIs LogicalMode n nf, binderIs ProgrammaticMode a af
      , n /= a, varType a `eqType` liftedTypeKind -> Right (n, a, body)
    _ -> Left "expected specified logical Nat and programmatic element binders"
  shape <- checkShape (varType n)
  (source, target) <- case splitFunTy_maybe arrow of
    Just (_, _, _, source, target) | arrow `eqType` mkVisFunTyManyU source target -> Right (source, target)
    _ -> Left "expected one ordinary programmatic payload argument"
  (fiber, left, right) <- case (source, target) of
    (TyConApp f [left, TyVarTy b], TyConApp g [right, TyVarTy c])
      | f == g, a == b, a == c -> Right (f, left, right)
    _ -> Left "expected two applications of the same data fiber"
  let fiberKind = mkVisFunTyManyM (varType n) (mkVisFunTyManyM liftedTypeKind liftedTypeKind)
  require "expected a lifted data fiber with nominal index and representational element roles"
    (isAlgTyCon fiber && not (isNewTyCon fiber) && tyConArity fiber == 2
      && tyConRoles fiber == [Nominal, Representational] && tyConKind fiber `eqType` fiberKind)
  require "expected distinct neutral fiber types" (not (source `eqType` target))
  require "expected one lifted boxed runtime payload in both fibers" $
    case (typePrimRep_maybe source, typePrimRep_maybe target) of
      (Just before@[BoxedRep (Just Lifted)], Just after@[BoxedRep (Just Lifted)]) ->
        primRepsCompatible (targetPlatform flags) before after
      _ -> False
  f <- checkEndo shape n left
  g <- checkEndo shape n right
  checkPremises lint shape n f g
  let clean = mkExportedVanillaId (idName decl) (idType decl)
  pure (NatEntry clean source target)
  where
    binderIs mode v flag = isTyVar v && varTermMode v == mode
      && cmpForAllTyFlagExactly flag (InvisibleForAll mode SpecifiedSpec) == EQ

checkShape :: Type -> Either String NatShape
checkShape domain@(TyConApp nat [])
  | isNativeClosedIndexType domain =
      let signature con = case dataConFullSig con of
            ([], [], [], [], fields, result) | eqType result domain -> Just (map scaledThing fields)
            _ -> Nothing
          constructors = [(promoteDataCon con, signature con) | con <- tyConDataCons nat]
      in case ([z | (z, Just []) <- constructors],
               [s | (s, Just [child]) <- constructors, child `eqType` domain]) of
           ([z], [s]) | length constructors == 2 && tyConArity z == 0 && tyConArity s == 1 ->
             Right (NatShape domain z s)
           _ -> Left "expected exactly one nullary and one unary recursive Nat constructor"
checkShape _ = Left "expected a closed structural Nat kind"

checkEndo :: NatShape -> TyVar -> Type -> Either String NatEndo
checkEndo shape@(NatShape domain _ _) n kinded =
  case kinded of
    TyVarTy v | v == n -> Right NatIdentity
    TyConApp family args
      | tyConArity family == length args
      , Just (CTF (Just _)) <- closedTypeFamily_maybe family
      , (before, TyVarTy v : after) <- break (not . finiteNat shape) args
      , v == n, all (finiteNat shape) after
      , typeKind kinded `eqType` domain ->
        Right (NatFamily family before after)
    _ -> Left "expected a saturated closed Nat endomorphism with one lexical argument"

finiteNat :: NatShape -> Type -> Bool
finiteNat (NatShape _ z _) (TyConApp con []) = con == z
finiteNat shape@(NatShape _ _ s) (TyConApp con [n]) = con == s && finiteNat shape n
finiteNat _ _ = False

applyEndo :: NatEndo -> Type -> Type
applyEndo NatIdentity n = n
applyEndo (NatFamily family before after) n = mkTyConApp family (before ++ (n : after))

checkPremises :: LintConfig -> NatShape -> TyVar -> NatEndo -> NatEndo -> Either String ()
checkPremises lint shape@(NatShape _ z s) n f g = do
  let zero = mkTyConTy z
      succOf x = mkTyConApp s [x]
      step family = do
        let predecessor = mkTyVarTy n
            next = succOf predecessor
        proof <- reduce family next
        verifyCo [n] (applyEndo family next) (succOf (applyEndo family predecessor)) proof
  left <- reduce f zero
  right <- reduce g zero
  let Pair _ leftBase = coercionKind left
      Pair _ rightBase = coercionKind right
  require "expected a common finite base reduct"
    (finiteNat shape leftBase && finiteNat shape rightBase && leftBase `eqType` rightBase)
  verifyCo [] (applyEndo f zero) (applyEndo g zero) (mkTransCo left (mkSymCo right))
  step f
  step g
  where
    reduce NatIdentity index = Right (mkNomReflCo index)
    reduce (NatFamily family before after) index =
      case reduceTyFamApp_maybe emptyFamInstEnvs Nominal family (before ++ (index : after)) of
        Just (Reduction co _) -> Right co
        Nothing -> Left "closed family has no applicable constructor equation"
    verifyCo binders lhs rhs co = do
      let vars = mkVarSet binders
          Pair actualL actualR = coercionKind co
      require "invalid nominal Nat induction premise"
        (coercionRole co == Nominal && lhs `eqType` actualL && rhs `eqType` actualR
          && tyCoVarsOfCo co `subVarSet` vars
          && isEmptyBag (snd (lintCoercion_InScope lint (mkInScopeSet vars) co)))

prepareEntry :: HscEnv -> DynFlags -> Module -> NatEntry -> IO CgStgTopBinding
prepareEntry env flags modl (NatEntry entry source target) = do
  unique <- uniqFromTag StgTag
  let arg = mkLocalId (mkSystemVarName unique (fsLit "payload")) manyDataConTy source
      rhs = StgRhsClosure noExtFieldSilent dontCareCCS ReEntrant [arg] (StgApp arg []) target
  (bindings, _) <- stg2stg (hsc_logger env) [] (initStgPipelineOpts flags False) modl
    [StgTopLifted (StgNonRec entry rhs)]
  case bindings of
    [(binding@(StgTopLifted (StgNonRec b
         (StgRhsClosure free _ ReEntrant [payload] (StgApp occurrence []) result))), _)]
      | b == entry, payload == arg, occurrence == arg
      , isEmptyDVarSet free
      , idType b `eqType` idType entry, idType payload `eqType` source
      , idType occurrence `eqType` source, result `eqType` target -> pure binding
    _ -> throwGhcExceptionIO (ProgramError "Invalid native Nat declaration: expected one checked STG binding")

require :: String -> Bool -> Either String ()
require message ok = unless ok (Left message)
