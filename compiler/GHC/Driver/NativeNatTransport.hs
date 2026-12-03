-- | A body-free native entry for the checked unary Nat transport fragment.
-- The caller supplies an Id from a checked declaration. This entry does not
-- write an interface or introduce a Core binding for the neutral transport.
module GHC.Driver.NativeNatTransport (hscGenNativeNatTransportHardCode) where

import GHC.Prelude

import GHC.Builtin.Modules (gHC_INTERNAL_TYPENATS)
import GHC.Builtin.WiredIn.Types (liftedTypeKind, manyDataConTy, unmatchableDataConTy)
import GHC.Core.Coercion (Role(..), Coercion, coercionKind, coercionRole,
                          mkNomReflCo, mkSymCo, mkTransCo, mkTyConAppCo, mkUnbranchedAxInstCo)
import GHC.Core.Coercion.Axiom (ClosedTyFam(..), coAxiomName, coAxiomRole)
import GHC.Core.DataCon (dataConFullSig, promoteDataCon)
import GHC.Core.FamInstEnv (FamInstEnvs, FamInstMatch(..), fi_axiom,
                           emptyFamInstEnv, emptyFamInstEnvs, extendFamInstEnvList,
                           lookupFamInstEnv, reduceTyFamApp_maybe)
import GHC.Core.Lint (LintConfig, lintCoercion_InScope)
import GHC.Core.Reduction (Reduction(..))
import GHC.Core.TyCo.Compare (eqType)
import GHC.Core.TyCo.FVs (tyCoVarsOfCo)
import GHC.Core.TyCo.Rep (Type(..), TyLit(NumTyLit), scaledThing)
import GHC.Core.TyCon
import GHC.Core.Type (coreFullView, isNativeClosedIndexType, mkTyConApp, mkTyConTy,
                      mkTyVarTy, mkVisFunTyManyM, mkVisFunTyManyU, splitFunTy_maybe, typeKind)
import GHC.Data.Bag (isEmptyBag)
import GHC.Data.FastString (fsLit)
import GHC.Data.Pair (Pair(..))
import GHC.Driver.Backend (DefunctionalizedCodeOutput(NcgCodeOutput), backendCodeOutput)
import GHC.Driver.Config.Core.Lint (initLintConfig)
import GHC.Driver.Config.Stg.Pipeline (initStgPipelineOpts)
import GHC.Driver.Env
import GHC.Driver.Hooks (stgToCmmHook, cmmToRawCmmHook)
import GHC.Driver.Main.Compile (hscGenHardCode)
import GHC.Driver.Plugins (hasActiveLatePlugins)
import GHC.Driver.Session
import GHC.Stg.Pipeline (stg2stg)
import GHC.Stg.Syntax
import qualified GHC.StgToCmm as Native
import GHC.StgToCmm.Config (stgToCmmThisModule)
import GHC.Types.Basic (Levity(Lifted))
import GHC.Types.CostCentre (dontCareCCS)
import GHC.Types.ForeignStubs (ForeignStubs(NoStubs))
import GHC.Types.Id (idName, idType, mkExportedVanillaId, mkLocalId)
import GHC.Types.Name (mkSystemVarName, nameModule_maybe, nameOccName)
import GHC.Types.Name.Occurrence (mkTcOcc)
import GHC.Types.RepType (PrimRep(BoxedRep), typePrimRep_maybe)
import GHC.Types.Unique (UniqueTag(StgTag))
import GHC.Types.Unique.Supply (uniqFromTag)
import GHC.Types.Var
import GHC.Types.Var.Env (mkInScopeSet)
import GHC.Types.Var.Set (isEmptyDVarSet, mkVarSet, subVarSet)
import GHC.Unit.External (eps_fam_inst_env)
import GHC.Unit.Home.Graph (allInstances)
import GHC.Unit.Module (Module)
import GHC.Unit.Module.Location (ModLocation)
import GHC.Unit.Module.ModGuts (CgGuts(..))
import GHC.Utils.Panic (GhcException(ProgramError), throwGhcExceptionIO)
import GHC.Utils.TmpFs (TempDir(TempDir), initTmpFs, withTempDirectory)

import Control.Exception (mask)
import Control.Monad (unless)
import Control.Monad.IO.Class (liftIO)
import Data.IORef (newIORef, readIORef, writeIORef)
import Data.Maybe (isNothing)
import System.Directory (renameFile)
import System.FilePath ((</>), takeDirectory, takeFileName)

-- | A decoded unary Nat domain and its two promoted constructors.
data NatShape = NatShape Type TyCon TyCon

-- | A saturated endomorphism with one Nat argument hole.
data NatEndo = NatIdentity | NatFamily TyCon [Reduction] [Reduction]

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

This API generates assembly only. A future source entry must connect the
same checked Name to Tidy and interface publication separately.
-}

-- | Generate native assembly for one verified body-free declaration.
-- Only this explicit API entry installs the private code generation hook.
hscGenNativeNatTransportHardCode
  :: HscEnv -> CgGuts -> ModLocation -> FilePath -> Id
  -> IO FilePath
hscGenNativeNatTransportHardCode env guts location output declaration = do
  let dflags = hsc_dflags env
      modl = cg_module guts
      hooks = hsc_hooks env
      empty_source = case cg_foreign guts of
        NoStubs -> null (cg_binds guts) && null (cg_tycons guts)
          && null (cg_ccs guts) && null (cg_foreign_files guts)
          && null (cg_spt_entries guts) && isNothing (cg_modBreaks guts)
        _ -> False
      using_ncg = case backendCodeOutput (backend dflags) of
        Just NcgCodeOutput -> True
        _ -> False
      safe_flags = using_ncg
        && ways dflags == mempty
        && not (any (`gopt` dflags)
             [ Opt_DeferTypeErrors, Opt_DeferTypedHoles, Opt_DeferOutOfScopeVariables
             , Opt_Hpc, Opt_InfoTableMap, Opt_WriteIfSimplifiedCore
             , Opt_ByteCode, Opt_ByteCodeAndObjectCode ])
  runCheck "unsupported producer mode or mixed ordinary bindings" $
    safe_flags && empty_source && not (hasActiveLatePlugins env)
      && isNothing (stgToCmmHook hooks) && isNothing (cmmToRawCmmHook hooks)
  let flags = gopt_set (gopt_set dflags Opt_DoStgLinting) Opt_DoCmmLinting
      lint = initLintConfig flags []
  eps <- hscEPS env
  (_, home) <- allInstances (hsc_HUG env)
  let families = (eps_fam_inst_env eps, extendFamInstEnvList emptyFamInstEnv home)
  entry <- either failNat pure (checkEntry lint families flags modl declaration)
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
  where
    runCheck message ok = unless ok (failNat message)
    failNat = throwGhcExceptionIO . ProgramError . ("Invalid native Nat declaration: " ++)

checkEntry :: LintConfig -> FamInstEnvs -> DynFlags -> Module -> Id -> Either String NatEntry
checkEntry lint families flags modl decl = do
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
  (left, right) <- checkFiber (varType n) a source target
  require "expected distinct neutral fiber types" (not (source `eqType` target))
  require "expected one lifted boxed runtime payload in both fibers" $
    case (typePrimRep_maybe source, typePrimRep_maybe target) of
      (Just before@[BoxedRep (Just Lifted)], Just after@[BoxedRep (Just Lifted)]) ->
        primRepsCompatible (targetPlatform flags) before after
      _ -> False
  f <- checkEndo lint families shape n left
  g <- checkEndo lint families shape n right
  checkPremises lint shape n f g
  let clean = mkExportedVanillaId (idName decl) (idType decl)
  pure (NatEntry clean source target)
  where
    binderIs mode v flag = isTyVar v && varTermMode v == mode
      && cmpForAllTyFlagExactly flag (InvisibleForAll mode SpecifiedSpec) == EQ

-- | Find the index slot in two applications of the same data type. The other
-- slot must contain the same lexical element binder in both applications.
checkFiber :: Type -> TyVar -> Type -> Type -> Either String (Type, Type)
checkFiber domain element source target = case (source, target) of
  (TyConApp f [firstL, secondL], TyConApp g [firstR, secondR])
    | f == g, isAlgTyCon f, not (isNewTyCon f), tyConArity f == 2
    , let usesElement (TyVarTy v) = v == element
          usesElement _ = False
          hasKind a b = eqType (tyConKind f) (mkVisFunTyManyM a (mkVisFunTyManyM b liftedTypeKind))
    -> case tyConRoles f of
        [Nominal, Representational]
          | usesElement secondL && usesElement secondR && hasKind domain liftedTypeKind -> Right (firstL, firstR)
        [Representational, Nominal]
          | usesElement firstL && usesElement firstR && hasKind liftedTypeKind domain -> Right (secondL, secondR)
        _ -> Left "expected a lifted data fiber with nominal index and representational element roles"
  _ -> Left "expected two applications of the same data fiber"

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

checkEndo :: LintConfig -> FamInstEnvs -> NatShape -> TyVar -> Type -> Either String NatEndo
checkEndo lint families shape@(NatShape domain _ _) n kinded =
  case coreFullView kinded of
    TyVarTy v | v == n -> Right NatIdentity
    TyConApp family args
      | tyConArity family == length args
      , Just (CTF (Just _)) <- closedTypeFamily_maybe family
      , (before, _ : after) <- break isIndex args
      , typeKind kinded `eqType` domain ->
        NatFamily family <$> traverse fixed before <*> traverse fixed after
    _ -> Left "expected a saturated closed Nat endomorphism with one lexical argument"
  where
    isIndex (TyVarTy v) = v == n
    isIndex _ = False
    fixed = checkFixedNat lint families shape

{- Note [Fixed numeral arguments in native Nat transport]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
The stored type of `plus n 0` can contain a checked source-table family and
the synonym `NaturalLiteral Nat 0`. Keep the actual closed family and lift
the nominal argument reductions into its application. The original source
and result types remain the entry's types.

For a literal zero, accept only the standard `FromNatural`, with one
matching nominal family axiom in the module that defines this Nat. The
axiom can return a finite tree directly or by one equation of a closed
family from that same module. This covers the Peano conversion of zero.
It does not run the solver, use dictionaries or normalize an open
endomorphism. Recheck the endpoints and lint the composed coercion.
-}

-- | Prove a fixed Nat argument finite. See Note [Fixed numeral arguments in native Nat transport].
checkFixedNat :: LintConfig -> FamInstEnvs -> NatShape -> Type -> Either String Reduction
checkFixedNat lint families shape@(NatShape domain _ _) input
  | finiteNat shape input = Right (Reduction (mkNomReflCo input) input)
  | TyConApp nat [] <- domain
  , Just owner <- nameModule_maybe (tyConName nat)
  , TyConApp family args@[target, LitTy (NumTyLit 0)] <- coreFullView input
  , let familyName = tyConName family
  , nameModule_maybe familyName == Just gHC_INTERNAL_TYPENATS
  , nameOccName familyName == mkTcOcc "FromNatural"
  , isOpenTypeFamilyTyCon family, tyConArity family == 2
  , target `eqType` domain
  , [FamInstMatch { fim_instance = inst,
                    fim_tys = tys, fim_cos = [] }] <- lookupFamInstEnv families family args
  , let ax = fi_axiom inst
  , coAxiomRole ax == Nominal, nameModule_maybe (coAxiomName ax) == Just owner = do
      let co = mkUnbranchedAxInstCo Nominal ax tys []
          Pair _ rhs = coercionKind co
          finished = case rhs of
            TyConApp tc ts
              | nameModule_maybe (tyConName tc) == Just owner
              , Just (CTF (Just _)) <- closedTypeFamily_maybe tc
              , length ts == tyConArity tc
              , Just (Reduction step result) <- reduceTyFamApp_maybe emptyFamInstEnvs Nominal tc ts
              -> Reduction (mkTransCo co step) result
            _ -> Reduction co rhs
      case finished of
        Reduction proof result | finiteNat shape result -> do
          verifyNatCo lint [] input result proof
          pure finished
        _ -> Left "fixed Nat numeral did not reduce to a finite constructor tree"
  | otherwise = Left "expected a fixed finite Nat argument or a unique owned FromNatural zero equation"

finiteNat :: NatShape -> Type -> Bool
finiteNat (NatShape _ z _) (TyConApp con []) = con == z
finiteNat shape@(NatShape _ _ s) (TyConApp con [n]) = con == s && finiteNat shape n
finiteNat _ _ = False

-- | Lift the fixed argument reductions through an endomorphism at this index.
applyEndo :: NatEndo -> Type -> Reduction
applyEndo NatIdentity n = Reduction (mkNomReflCo n) n
applyEndo (NatFamily family before after) n =
  let args = before ++ (Reduction (mkNomReflCo n) n : after)
  in Reduction (mkTyConAppCo Nominal family (map reductionCoercion args))
               (mkTyConApp family (map reductionReducedType args))

checkPremises :: LintConfig -> NatShape -> TyVar -> NatEndo -> NatEndo -> Either String ()
checkPremises lint shape@(NatShape _ z s) n f g = do
  let zero = mkTyConTy z
      succOf x = mkTyConApp s [x]
      step family = do
        let predecessor = mkTyVarTy n
            next = succOf predecessor
            nextCall@(Reduction nextArgs _) = applyEndo family next
            Reduction predArgs normalPred = applyEndo family predecessor
            Pair originalNext _ = coercionKind nextArgs
            Pair originalPred _ = coercionKind predArgs
            close = mkTyConAppCo Nominal s [mkSymCo predArgs]
        Reduction proof rhs <- reduce nextCall
        require "invalid nominal Nat induction premise" (rhs `eqType` succOf normalPred)
        verifyNatCo lint [n] originalNext (succOf originalPred) (mkTransCo proof close)
  let leftCall@(Reduction leftArgs _) = applyEndo f zero
      rightCall@(Reduction rightArgs _) = applyEndo g zero
      Pair originalLeft _ = coercionKind leftArgs
      Pair originalRight _ = coercionKind rightArgs
  Reduction left leftBase <- reduce leftCall
  Reduction right rightBase <- reduce rightCall
  require "expected a common finite base reduct"
    (finiteNat shape leftBase && finiteNat shape rightBase && leftBase `eqType` rightBase)
  verifyNatCo lint [] originalLeft originalRight (mkTransCo left (mkSymCo right))
  step f
  step g
  where
    reduce call@(Reduction argsCo ty) = case ty of
      TyConApp family args | Just (CTF (Just _)) <- closedTypeFamily_maybe family ->
        case reduceTyFamApp_maybe emptyFamInstEnvs Nominal family args of
          Just (Reduction co rhs) -> Right (Reduction (mkTransCo argsCo co) rhs)
          Nothing -> Left "closed family has no applicable constructor equation"
      _ -> Right call

-- | Check exact nominal endpoints and the permitted lexical scope.
verifyNatCo :: LintConfig -> [TyVar] -> Type -> Type -> Coercion -> Either String ()
verifyNatCo lint binders lhs rhs co = do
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
