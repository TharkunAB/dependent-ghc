-- | Higher-order structural subterm and parametric callback subterm helpers
-- for totality checking.
module GHC.Tc.Gen.Totality.Subterm
  ( repAltFields
  , hoRecFields
  , firstOrderRecFields
  , isFunLikeType
  , sameInductiveScc
  , ParamSource (..)
  , CallbackPlan
  , refineCallbackPlan
  , parametricCallbackPlan
  ) where

import GHC.Prelude

import GHC.Core.DataCon
  ( DataCon, dataConEqSpecPreds, dataConExTyCoVars, dataConFullSig
  , dataConHasLateEvidence, dataConRepArgTys, dataConTyCon, eqSpecPair )
import GHC.Core.FamInstEnv (FamInstEnvs)
import GHC.Core.Multiplicity (scaledThing)
import GHC.Core.Positivity
  ( FamReachCache
  , computeDatatypeSccs
  , isAlgDataTyCon
  , normaliseField
  )
import GHC.Core.TyCo.FVs (tyCoVarsOfType)
import GHC.Core.TyCo.Rep (Type (..))
import GHC.Core.TyCon
  ( TyCon
  , isCoinductiveTyCon
  , isFamilyTyCon
  , isNewTyCon
  , tyConDataCons
  , tyConName
  , tyConTyVars
  )
import GHC.Core.Type (coreFullView, splitAppTys, tyConAppTyCon_maybe)
import GHC.Types.Id (Id)
import GHC.Types.Name (Name, nameModule_maybe)
import GHC.Types.Name.Env (NameEnv, lookupNameEnv)
import GHC.Types.Name.Set (NameSet, elemNameSet, unitNameSet)
import GHC.Types.Var (TyVar, Var, binderType, binderVar, isId, isInvisibleFunArg, tyVarKind, varType)
import GHC.Types.Var.Set
  ( VarSet, delVarSet, elemVarSet
  , intersectVarSet, isEmptyVarSet, mkVarSet, unitVarSet )
import GHC.Unit.Module (moduleUnit)
import GHC.Utils.Misc (equalLength)

import Data.Maybe (fromMaybe, mapMaybe)

{- Note [Higher-order structural subterms and Acc]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
A strictly positive inductive datatype can have function-typed recursive
fields, such as the accessibility predicate

  data Acc r x where
    Acc :: (forall y. r y x -> Acc r y) -> Acc r x

or infinitely branching trees (@data Inf = Leaf | Node (Nat -> Inf)@) or
W-types. When a match binds a field @f@ of constructor @C@ of datatype @T@,
applying @f@ to arguments yields a strict structural subterm of @C f@,
provided @f@'s declared field type in @C@ has at least one value arrow and
returns a datatype @T'@ in the same strictly positive inductive SCC as @T@
(Abel and Altenkirch, JFP 2002; Agda and Rocq guard conditions).

Soundness requires two separate environments with strict invariants:

  1. 'we_ho_funs' maps a local variable @g@ to its originating pattern-bound
     field @root@ only when @g@'s declared type satisfies 'isHoRecField' (or
     @g@ is a type-only or curried partial application of a variable already
     in 'we_ho_funs' whose result is still function-typed).
  2. 'we_ho_vals' maps a local variable @x@ to @root@ only when @x@ is a
     non-function inductive subterm value obtained either by fully applying a
     'we_ho_funs' variable to value arguments or by projecting a direct
     first-order same-SCC inductive field ('firstOrderRecFields') from a
     'we_ho_vals' scrutinee. 'hoFunRoot' never consults 'we_ho_vals'.

Both restrictions are necessary for soundness:

  * An unrelated polymorphic function field such as
    @data WrapId = WrapId (forall a. a -> a)@ fails 'isHoRecField', so
    @badWrapId w@(WrapId f) = badWrapId (f w)@ is rejected.
  * When matching a subterm value @case f Zero of MkSneaky idFun g -> ...@ on
    @data Sneaky = Leaf | MkSneaky (forall a. a -> a) (Nat -> Sneaky)@, only
    @g@ satisfies 'isHoRecField' (so @g -> f@ enters 'we_ho_funs'), while
    @idFun@ satisfies neither 'isHoRecField' nor 'isFirstOrderRecField' and
    enters neither map. Thus @loop (idFun s)@ is rejected, whereas genuine
    multi-step @Acc@ peeling (@case f y lt of Acc g -> go y2 (g y2 lt2)@) and
    curried applications (@let h = f y in go y (h lt)@) remain accepted.
  * Requiring 'any isValArg args' and @not (isFunLikeType (exprType e))@
    ensures that a type-only or partial application of @f@ stays in
    'we_ho_funs' and is never treated as a saturated subterm value.
-}

-- | Align ordinary constructor alternative binders with 'dataConRepArgTys',
-- stripping leading existential type and coercion variables
-- ('dataConExTyCoVars'). Return empty for constructors with late evidence
-- ('dataConHasLateEvidence').
repAltFields :: DataCon -> [Var] -> [(Id, Type)]
repAltFields dc ordinary_fields
  | dataConHasLateEvidence dc = []
  | let rep_fields = drop (length (dataConExTyCoVars dc)) ordinary_fields
        rep_tys    = map scaledThing (dataConRepArgTys dc)
  , rep_fields `equalLength` rep_tys
  , all isId rep_fields
  = zip rep_fields rep_tys
  | otherwise = []

-- | Pattern-bound fields of @dc@ whose declared type is a strictly positive
-- recursive higher-order field (for example @f@ in @Acc f@ or @Node f@).
-- See Note [Higher-order structural subterms and Acc].
hoRecFields :: FamInstEnvs -> (TyCon -> Bool) -> (TyCon -> TyCon -> Bool) -> DataCon -> [Var] -> [Id]
hoRecFields fam_envs non_pos same_scc dc ordinary_fields
  | non_pos tc || isCoinductiveTyCon tc = []
  | otherwise  =
      [ f
      | (f, arg_ty) <- repAltFields dc ordinary_fields
      , isHoRecField fam_envs same_scc tc arg_ty
      ]
  where
    tc = dataConTyCon dc

-- | Pattern-bound fields of @dc@ whose declared type is a direct first-order
-- occurrence of a datatype in the same strictly positive inductive SCC as
-- @dc@ (with no function arrows).
-- See Note [Higher-order structural subterms and Acc].
firstOrderRecFields :: FamInstEnvs -> (TyCon -> Bool) -> (TyCon -> TyCon -> Bool) -> DataCon -> [Var] -> [Id]
firstOrderRecFields fam_envs non_pos same_scc dc ordinary_fields
  | non_pos tc || isCoinductiveTyCon tc = []
  | otherwise  =
      [ f
      | (f, arg_ty) <- repAltFields dc ordinary_fields
      , isFirstOrderRecField fam_envs same_scc tc arg_ty
      ]
  where
    tc = dataConTyCon dc

-- | Does @ty@ take at least one value argument and return a datatype in the
-- same strictly positive inductive SCC as @tc@?
isHoRecField :: FamInstEnvs -> (TyCon -> TyCon -> Bool) -> TyCon -> Type -> Bool
isHoRecField fam_envs same_scc tc = go False False
  where
    go normed seen_arrow ty = case coreFullView ty of
      FunTy _ _ _ _ res  -> go normed True res
      DepFunTy _ _ res   -> go normed True res
      ForAllTy _ _ res   -> go normed seen_arrow res
      DepDictTy _ res    -> go normed seen_arrow res
      CastTy inner _     -> go normed seen_arrow inner
      app@(AppTy {})
        | not normed
        , Just hd <- tyConAppTyCon_maybe (coreFullView (fst (splitAppTys app)))
        , isFamilyTyCon hd
        -> go True seen_arrow (normaliseField fam_envs ty)
      TyConApp res_tc _
        | not normed, isFamilyTyCon res_tc
        -> go True seen_arrow (normaliseField fam_envs ty)
        | otherwise
        -> seen_arrow && same_scc tc res_tc
      _                  -> False

-- | Does @ty@ directly name a datatype in the same strictly positive inductive
-- SCC as @tc@ with no function arrows?
isFirstOrderRecField :: FamInstEnvs -> (TyCon -> TyCon -> Bool) -> TyCon -> Type -> Bool
isFirstOrderRecField fam_envs same_scc tc = go False
  where
    go normed ty = case coreFullView ty of
      CastTy inner _    -> go normed inner
      app@(AppTy {})
        | not normed
        , Just hd <- tyConAppTyCon_maybe (coreFullView (fst (splitAppTys app)))
        , isFamilyTyCon hd
        -> go True (normaliseField fam_envs ty)
      TyConApp res_tc _
        | not normed, isFamilyTyCon res_tc
        -> go True (normaliseField fam_envs ty)
        | otherwise
        -> same_scc tc res_tc
      _                 -> False

-- | Does @ty@ still expect at least one value argument (after stripping
-- outer erased quantifiers, dictionary binders, and casts)?
isFunLikeType :: FamInstEnvs -> Type -> Bool
isFunLikeType fam_envs = go False
  where
    go normed ty = case coreFullView ty of
      FunTy {}         -> True
      DepFunTy {}      -> True
      ForAllTy _ _ res -> go normed res
      DepDictTy _ res  -> go normed res
      CastTy inner _   -> go normed inner
      app@(AppTy {})
        | not normed
        , Just hd <- tyConAppTyCon_maybe (coreFullView (fst (splitAppTys app)))
        , isFamilyTyCon hd
        -> go True (normaliseField fam_envs ty)
      TyConApp tc _
        | not normed, isFamilyTyCon tc
        -> go True (normaliseField fam_envs ty)
      _                -> False

-- | Is @res_tc@ in the same strictly positive inductive SCC as @tc@?
-- Uses the shared lazy SCC map from 'computeDatatypeSccs'.
sameInductiveScc :: FamReachCache -> FamInstEnvs -> (TyCon -> Bool)
                 -> NameEnv ([TyCon], NameSet) -> TyCon -> TyCon -> Bool
sameInductiveScc fam_cache fam_envs non_pos scc_env tc res_tc
  | isCoinductiveTyCon tc || isCoinductiveTyCon res_tc = False
  | res_tc == tc = True
  | isAlgDataTyCon res_tc
  , not (non_pos res_tc)
  , sameUnit tc res_tc
  = tyConName res_tc `elemNameSet` sccNamesOf tc
  | otherwise = False
  where
    sameUnit t t' =
      fmap moduleUnit (nameModule_maybe (tyConName t))
        == fmap moduleUnit (nameModule_maybe (tyConName t'))
    sccNamesOf t = case lookupNameEnv scc_env (tyConName t) of
      Just (_, names) -> names
      Nothing ->
        maybe (unitNameSet (tyConName t)) snd
              (lookupNameEnv (computeDatatypeSccs fam_cache fam_envs [t]) (tyConName t))

{- Note [Callback subterms in interfaces]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
A total higher-order function can invoke its callback with a smaller input,
with its original input, or with a value that the callback returned. Its
totality verdict alone does not distinguish these cases.

The provider can establish one additional fact from its desugared body:
every invocation of a particular unary callback supplies a proper
constructor subterm of a particular input. Record the two value-argument
positions and the provider arity. Use the same positions as the size-change
call graph, including dictionary and coercion arguments. The ordinary
totality check must independently establish an unconditional built-in
verdict before the fact can be used or exported.

For a local provider, check the verdict from an already classified SCC.
For an imported provider, read its recorded verdict and callback summary.
The usual rule-head eligibility and saturation checks still apply. The plan
adds a bound on the callback argument; the size-change graph still has to
relate the provider's actual input to the caller's parameters. For example,
calling a scanner on a newly built singleton does not establish a decrease
from its element. See Note [Parametric higher-order callback subterms].

A combinator of type @(a -> Bool) -> a -> [a] -> Bool@ can take the
callback argument from either of its last two inputs. If the body only
uses list elements, keep that single source for the callback. Otherwise
the unused scalar input can add a non-decreasing edge. Preserve any
independently inferred bounds on the other callbacks.
-}

{- Note [Parametric higher-order callback subterms]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
Recursive functions frequently traverse recursive values through verified-total
higher-order combinators, such as @map@, @foldr@, @zipWith@, @bimap@, or an
indexed relation eliminator such as

  fieldStepUnique
    :: (forall l x r. red (lit l) x -> r)
    -> (forall x a b. red x a -> red x b -> a :~: b)
    -> FieldStep lit red ord xs ys
    -> FieldStep lit red ord xs zs
    -> ys :~: zs

Without callback analysis, passing an SCC member @f@ as a callback causes
'walkHead' to record @f@ in 'wo_vals', rejecting the SCC with
'EscapingRecursion'.

When a call @comb args@ applies a verified-total, rule-free, non-SCC binding
@comb@, parametricity bounds every value of a universally quantified type
variable @alpha@ that @comb@ can pass to a callback, provided all of the
following conditions hold:

  1. @alpha@ does not occur free in any class or equality constraint of @comb@,
     nor in the kind of any other outer type parameter of @comb@.
  2. Every value parameter of @comb@ that mentions @alpha@ is one of:
       * a bare @alpha u1 ... uk@ (with @alpha@ absent from @u1 ... uk@) or a
         parametric strictly-positive newtype over @alpha@ (supplying a weak
         bound 'CbSrcWeak', @<=@);
       * a strictly positive algebraic @data@ container (not a @newtype@)
         whose constructors keep @alpha@ strictly positive and absent from
         'dataConEqSpecPreds', constructor @theta@, existential kinds, and type
         families (supplying a strict bound 'CbSrcStrict', emitting 'ArgElemOf');
       * a callback function whose value arguments are either unrelated to
         @alpha@ or bare @alpha u1 ... uk@, whose constraints and return type
         do not mention @alpha@.
     Any other parameter mentioning @alpha@ (such as a producer @Int -> alpha@,
     an endomorphism @alpha -> alpha@, a callback returning @Maybe (F alpha)@,
     or a GADT equating @alpha ~ T@) disqualifies @alpha@.
  3. At least one @alpha@-supplying argument is present, and the remaining
     result type of @comb@ does not place @alpha@ in any contravariant or
     function-argument position (rejecting partial applications of @comb@ that
     still expect another @alpha@ input).

Under these conditions, every @alpha@ value supplied to a callback originates
either from a strict structural subterm of one of the 'CbSrcStrict' algebraic
data arguments ('ArgElemOf') or from one of the 'CbSrcWeak' arguments.
Because 'ArgElemOf' only certifies a strict decrease against patterns greater
than or equal to the container argument, newly constructed wrappers such as
@map f [n]@ do not produce a decrease against @n@.
-}

-- | A value argument of a parametric combinator that supplies elements of a
-- universally quantified type variable.
-- See Note [Parametric higher-order callback subterms].
data ParamSource
  = CbSrcStrict !Int
    -- ^ Strictly positive algebraic data container at value-argument index (@<@).
  | CbSrcWeak !Int
    -- ^ Bare @alpha@ or parametric newtype at value-argument index (@<=@).

-- | Map from callback value-argument index to per-parameter source lists.
-- 'Just srcs' constrains a callback parameter to originate from @srcs@;
-- 'Nothing' marks a callback parameter unrelated to any tracked type variable.
type CallbackPlan = [(Int, [Maybe [ParamSource]])]

-- | Use a verified body bound to refine a unary callback's existing bounds.
-- Keep bounds for other callbacks and any bound with no matching root.
refineCallbackPlan :: Maybe CallbackPlan -> Maybe (Int, Int) -> Maybe CallbackPlan
refineCallbackPlan inferred Nothing = inferred
refineCallbackPlan inferred (Just (slot, root)) = Just (refine (fromMaybe [] inferred))
  where
    precise = (slot, [Just [CbSrcStrict root]])

    refine [] = [precise]
    refine (entry@(slot', specs) : rest)
      | slot' /= slot = entry : refine rest
      | [Nothing] <- specs = precise : rest
      | [Just sources] <- specs, any sameRoot sources = precise : rest
      | otherwise = entry : rest

    sameRoot (CbSrcStrict i) = i == root
    sameRoot (CbSrcWeak i)   = i == root

-- | Role of one value parameter of a combinator with respect to a candidate
-- universally quantified type variable @alpha@.
data ParamAlphaRole
  = ParamUnrelated
  | ParamBareAlpha
  | ParamStrictContainer
  | ParamCallback ![Bool]
  | ParamUnsupported

-- | Compute parametric callback subterm bounds for a saturated or partially
-- applied call to a verified-total combinator with @n_val_args@ value arguments.
-- Returns 'Nothing' when no callback parameter receives parametric bounds.
-- See Note [Parametric higher-order callback subterms].
parametricCallbackPlan :: (TyCon -> Bool) -> Type -> Int -> Maybe CallbackPlan
parametricCallbackPlan non_pos comb_ty n_val_args
  | n_val_args <= 0 = Nothing
  | null merged     = Nothing
  | otherwise       = Just merged
  where
    (outer_tvs, outer_preds, val_params, res_ty) = peelCombType n_val_args comb_ty

    merged = foldl' mergePlan [] (mapMaybe planForAlpha outer_tvs)

    planForAlpha :: TyVar -> Maybe CallbackPlan
    planForAlpha alpha
      | any (\p -> not (disjointVS alpha_set (tyCoVarsOfType p))) outer_preds = Nothing
      | any (\tv -> tv /= alpha && not (disjointVS alpha_set (tyCoVarsOfType (tyVarKind tv)))) outer_tvs = Nothing
      | not (safeResultType non_pos alpha_set res_ty) = Nothing
      | otherwise =
          let classified = [ (idx, classifyParam non_pos alpha ty) | (idx, ty) <- val_params ]
          in if any (isUnsupported . snd) classified
               then Nothing
               else
                 let sources =
                       [ CbSrcStrict idx | (idx, ParamStrictContainer) <- classified ]
                       ++ [ CbSrcWeak idx | (idx, ParamBareAlpha) <- classified ]
                     callbacks =
                       [ (idx, [ if b then Just sources else Nothing | b <- mask ])
                       | (idx, ParamCallback mask) <- classified
                       ]
                 in if null sources || null callbacks
                      then Nothing
                      else Just callbacks
      where
        alpha_set = unitVarSet alpha
        isUnsupported ParamUnsupported = True
        isUnsupported _                = False

    mergePlan :: CallbackPlan -> CallbackPlan -> CallbackPlan
    mergePlan = foldl' insertOne
      where
        insertOne [] entry = [entry]
        insertOne ((k, slots) : rest) entry@(k', slots')
          | k == k', equalLength slots slots' =
              (k, zipWith mergeSlot slots slots') : rest
          | otherwise = (k, slots) : insertOne rest entry

        mergeSlot Nothing   y         = y
        mergeSlot x         Nothing   = x
        mergeSlot (Just xs) (Just ys) = Just (xs ++ ys)

-- | Peel up to @max_vals@ value binders (including invisible dictionaries and
-- coercions) from a combinator's polymorphic type.
peelCombType :: Int -> Type -> ([TyVar], [Type], [(Int, Type)], Type)
peelCombType max_vals = go 0 [] [] []
  where
    go !idx tvs preds params ty = case coreFullView ty of
      ForAllTy _ bndr res ->
        go idx (binderVar bndr : tvs) preds params res
      FunTy { ft_af = af, ft_arg = arg, ft_res = res }
        | idx < max_vals ->
            if isInvisibleFunArg af
              then go (idx + 1) tvs (arg : preds) params res
              else go (idx + 1) tvs preds ((idx, arg) : params) res
      DepFunTy _ bndr res
        | idx < max_vals ->
            go (idx + 1) tvs preds ((idx, varType bndr) : params) res
      DepDictTy d res
        | idx < max_vals ->
            go (idx + 1) tvs (varType d : preds) params res
      other -> (reverse tvs, reverse preds, reverse params, other)

-- | Check whether @alpha_set@ is safe in the remaining result type of a
-- combinator: no remaining arrows or contravariant positions may accept
-- @alpha_set@ inputs.
safeResultType :: (TyCon -> Bool) -> VarSet -> Type -> Bool
safeResultType non_pos alpha_set ty
  | disjointVS alpha_set (tyCoVarsOfType ty) = True
  | otherwise = case coreFullView ty of
      FunTy {}    -> False
      DepFunTy {} -> False
      DepDictTy {} -> False
      ForAllTy _ bndr res ->
        disjointVS alpha_set (tyCoVarsOfType (binderType bndr))
          && safeResultType non_pos (delVarSet alpha_set (binderVar bndr)) res
      _ -> checkParamFieldPos non_pos [] alpha_set ty

-- | Classify one value parameter of a combinator with respect to @alpha@.
classifyParam :: (TyCon -> Bool) -> TyVar -> Type -> ParamAlphaRole
classifyParam non_pos alpha ty0
  | disjointVS alpha_set (tyCoVarsOfType ty) = ParamUnrelated
  | isHeadInVarSet alpha_set ty              = ParamBareAlpha
  | Just mask <- classifyCallback alpha ty   = ParamCallback mask
  | TyConApp tc tc_args <- ty
  , isAlgDataTyCon tc
  , not (non_pos tc)
  , not (isCoinductiveTyCon tc)
  , equalLength tc_args (tyConTyVars tc)
  , let sub_idxs =
          [ i
          | (i, a) <- zip [0 :: Int ..] tc_args
          , not (disjointVS alpha_set (tyCoVarsOfType a))
          ]
  , not (null sub_idxs)
  , checkTyConParametric non_pos [] tc sub_idxs
  , all (\i -> checkParamFieldPos non_pos [] alpha_set (tc_args !! i)) sub_idxs
  = if isNewTyCon tc then ParamBareAlpha else ParamStrictContainer
  | otherwise = ParamUnsupported
  where
    alpha_set = unitVarSet alpha
    ty        = coreFullView ty0

-- | Recognise a callback function type whose value arguments are either
-- unrelated to @alpha@ or bare @alpha u1 ... uk@, and whose constraints and
-- return type do not mention @alpha@.
classifyCallback :: TyVar -> Type -> Maybe [Bool]
classifyCallback alpha = go False []
  where
    alpha_set = unitVarSet alpha
    go seen_arg acc ty = case coreFullView ty of
      ForAllTy _ bndr res
        | disjointVS alpha_set (tyCoVarsOfType (binderType bndr))
        , binderVar bndr /= alpha ->
            go seen_arg acc res
      FunTy { ft_af = af, ft_arg = arg, ft_res = res }
        | isInvisibleFunArg af ->
            if disjointVS alpha_set (tyCoVarsOfType arg)
              then go True (False : acc) res
              else Nothing
        | disjointVS alpha_set (tyCoVarsOfType arg) ->
            go True (False : acc) res
        | isHeadInVarSet alpha_set arg ->
            go True (True : acc) res
        | otherwise -> Nothing
      DepFunTy _ bndr res
        | let arg = varType bndr
        , disjointVS alpha_set (tyCoVarsOfType arg) ->
            go True (False : acc) res
        | isHeadInVarSet alpha_set (varType bndr) ->
            go True (True : acc) res
        | otherwise -> Nothing
      DepDictTy d res
        | disjointVS alpha_set (tyCoVarsOfType (varType d)) ->
            go True (False : acc) res
        | otherwise -> Nothing
      res
        | seen_arg
        , disjointVS alpha_set (tyCoVarsOfType res)
        , let mask = reverse acc
        , or mask ->
            Just mask
        | otherwise -> Nothing

-- | Check whether @ty@ is @tv u1 ... uk@ for some @tv@ in @tvs@, with @tvs@
-- absent from every argument @u1 ... uk@.
isHeadInVarSet :: VarSet -> Type -> Bool
isHeadInVarSet tvs ty = case coreFullView ty of
  TyVarTy tv   -> tv `elemVarSet` tvs
  AppTy fn arg -> disjointVS tvs (tyCoVarsOfType arg) && isHeadInVarSet tvs fn
  _            -> False

-- | Check whether algebraic datatype @tc@ is purely parametric and strictly
-- positive in the parameter positions @idxs@ across all of its constructors
-- (absent from GADT equalities, constructor theta, existential kinds, type
-- families, and negative arrow positions).
checkTyConParametric :: (TyCon -> Bool) -> [(Name, [Int])] -> TyCon -> [Int] -> Bool
checkTyConParametric non_pos visited tc idxs
  | not (isAlgDataTyCon tc) || non_pos tc || isCoinductiveTyCon tc = False
  | key `elem` visited                    = True
  | otherwise = all checkCon (tyConDataCons tc)
  where
    key     = (tyConName tc, idxs)
    visited' = key : visited
    tc_tvs  = tyConTyVars tc

    checkCon dc =
      let (univ_tvs, ex_tvs, eq_spec, theta, orig_args, _) = dataConFullSig dc
          dc_pos_tvs = mkVarSet [ tv | (i, tv) <- zip [0 :: Int ..] univ_tvs, i `elem` idxs ]
          eq_ok =
            all (\eq -> let (tv, rhs) = eqSpecPair eq
                        in not (tv `elemVarSet` dc_pos_tvs)
                           && disjointVS dc_pos_tvs (tyCoVarsOfType rhs)) eq_spec
            && all (\p -> disjointVS dc_pos_tvs (tyCoVarsOfType p)) (dataConEqSpecPreds dc)
          theta_ok = all (\p -> disjointVS dc_pos_tvs (tyCoVarsOfType p)) theta
          ex_ok    = all (\tv -> disjointVS dc_pos_tvs (tyCoVarsOfType (tyVarKind tv))) ex_tvs
      in equalLength univ_tvs tc_tvs
         && eq_ok && theta_ok && ex_ok
         && all (checkParamFieldPos non_pos visited' dc_pos_tvs . scaledThing) orig_args

-- | Check that every occurrence of @pos_tvs@ inside @ty@ is strictly positive
-- and purely parametric (never under a type family, cast, or left of an arrow).
checkParamFieldPos :: (TyCon -> Bool) -> [(Name, [Int])] -> VarSet -> Type -> Bool
checkParamFieldPos non_pos visited pos_tvs ty0
  | disjointVS pos_tvs (tyCoVarsOfType ty) = True
  | otherwise = case ty of
      TyVarTy tv -> tv `elemVarSet` pos_tvs
      AppTy fn arg ->
        disjointVS pos_tvs (tyCoVarsOfType arg) && isHeadInVarSet pos_tvs fn
      FunTy { ft_arg = arg, ft_res = res } ->
        disjointVS pos_tvs (tyCoVarsOfType arg)
          && checkParamFieldPos non_pos visited pos_tvs res
      DepFunTy _ bndr res ->
        disjointVS pos_tvs (tyCoVarsOfType (varType bndr))
          && checkParamFieldPos non_pos visited pos_tvs res
      ForAllTy _ bndr res ->
        disjointVS pos_tvs (tyCoVarsOfType (binderType bndr))
          && checkParamFieldPos non_pos visited (delVarSet pos_tvs (binderVar bndr)) res
      DepDictTy d res ->
        disjointVS pos_tvs (tyCoVarsOfType (varType d))
          && checkParamFieldPos non_pos visited pos_tvs res
      TyConApp tc args
        | isAlgDataTyCon tc
        , not (non_pos tc)
        , not (isCoinductiveTyCon tc)
        , equalLength args (tyConTyVars tc)
        , let sub_idxs =
                [ i
                | (i, a) <- zip [0 :: Int ..] args
                , not (disjointVS pos_tvs (tyCoVarsOfType a))
                ] ->
            checkTyConParametric non_pos visited tc sub_idxs
              && all (\i -> checkParamFieldPos non_pos visited pos_tvs (args !! i)) sub_idxs
      _ -> False
  where
    ty = coreFullView ty0

disjointVS :: VarSet -> VarSet -> Bool
disjointVS a b = isEmptyVarSet (intersectVarSet a b)
