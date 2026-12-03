-- | A body-free native entry for the checked unary Nat transport fragment.
-- The caller supplies an Id from a checked declaration. This entry does not
-- write an interface or introduce a Core binding for the neutral transport.
module GHC.Driver.NativeNatTransport (hscGenNativeNatTransportHardCode) where

import GHC.Prelude

import GHC.Builtin.WiredIn.Types (liftedTypeKind, manyDataConTy, unmatchableDataConTy)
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
import GHC.Types.Name (mkSystemVarName, nameModule_maybe)
import GHC.Types.RepType (PrimRep(BoxedRep), typePrimRep_maybe)
import GHC.Types.Unique (UniqueTag(StgTag))
import GHC.Types.Unique.Supply (uniqFromTag)
import GHC.Types.Var
import GHC.Types.Var.Env (mkInScopeSet)
import GHC.Types.Var.Set (isEmptyDVarSet, mkVarSet, subVarSet)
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
  entry <- either failNat pure (checkEntry lint flags modl declaration)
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
