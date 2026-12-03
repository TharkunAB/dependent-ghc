test('DepFail1', normal, compile_fail, [''])
test('RAE_T32a', req_th, compile_fail, [''])
test('TypeSkolEscape', normal, compile_fail, ['-fprint-explicit-runtime-reps'])
test('BadTelescope', normal, compile_fail, [''])
test('BadTelescope2', normal, compile_fail, [''])
test('BadTelescope3', normal, compile_fail, [''])
test('BadTelescope4', normal, compile_fail, [''])
test('BadTelescope5', normal, compile_fail, [''])
test('PromotedClass', normal, compile_fail, [''])
test('SelfDep', normal, compile_fail, [''])
test('SelfDepCls', normal, compile_fail, [''])
test('RenamingStar', normal, compile_fail, [''])
test('T11407', normal, compile_fail, [''])
test('T11334b', normal, compile_fail, [''])
test('T11471', normal, compile_fail, [''])
test('T12081', normal, compile_fail, [''])
test('T13135', normal, compile_fail, [''])
test('T13601', normal, compile_fail, [''])
test('T13780a', normal, compile_fail, [''])
test('T13780c', [extra_files(['T13780b.hs'])],
                multimod_compile_fail, ['T13780c', ''])
test('T13895', normal, compile_fail, [''])
test('T14066', normal, compile_fail, [''])
test('T14066c', normal, compile_fail, [''])
test('T14066d', normal, compile_fail, [''])
test('T14066e', normal, compile_fail, [''])
test('T14066f', normal, compile_fail, [''])
test('T14066g', normal, compile_fail, [''])
test('T14845_fail1', normal, compile_fail, [''])
test('T14845_fail2', normal, compile_fail, [''])
test('T14845_compile', normal, compile_fail, [''])
test('T15245', normal, compile_fail, [''])
test('T15215', normal, compile_fail, [''])
test('T15308', normal, compile_fail, ['-fno-print-explicit-kinds'])
test('T15343', normal, compile_fail, [''])
test('T15380', normal, compile_fail, [''])
test('T15588', normal, compile_fail, [''])
test('T15591b', normal, compile_fail, [''])
test('T15591c', normal, compile_fail, [''])
test('T15743c', normal, compile_fail, [''])
test('T15743d', normal, compile_fail, [''])
test('T15825', normal, compile_fail, [''])
test('T15859', normal, compile_fail, [''])
test('T15859a', normal, compile_fail, [''])
test('T15264', normal, compile_fail, [''])
test('T16326_Fail1', normal, compile_fail, [''])
test('T16326_Fail2', normal, compile_fail, [''])
test('T16326_Fail3', normal, compile_fail, [''])
test('T16326_Fail4', normal, compile_fail, [''])
test('T16326_Fail5', normal, compile_fail, [''])
test('T16326_Fail6', normal, compile_fail, [''])
test('T16326_Fail7', normal, compile_fail, [''])
test('T16326_Fail8', normal, compile_fail, [''])
test('T16326_Fail9', normal, compile_fail, [''])
test('T16326_Fail10', normal, compile_fail, [''])
test('T16326_Fail11', normal, compile_fail, [''])
test('T16326_Fail12', normal, compile_fail, [''])

test('T16391b', normal, compile_fail, ['-fprint-explicit-runtime-reps'])

# T16391b got an ASSERT error during -ddump-tc-trace (#19495)
# So we run it again with -ddump-tc-trace and a new name
# Little changes in the trace output don't matter; just search for "panic!"
test('T19495', [ grep_errmsg(r'panic!') ], compile_fail, ['-dsuppress-uniques -ddump-tc-trace'])

test('T16344', normal, compile_fail, [''])
test('T16344a', normal, compile_fail, [''])
test('T16418', normal, compile_fail, [''])
test('T17541', normal, compile_fail, [''])
test('T17541b', normal, compile_fail, [''])
test('T13135_simple', normal, compile_fail, [''])
test('T17131', normal, compile_fail, [''])
test('T14880', normal, compile_fail, [''])
test('T14880-2', normal, compile_fail, [''])
test('T15076', normal, compile_fail, [''])
test('T15076b', normal, compile_fail, [''])
test('T17687', normal, compile_fail, [''])
test('T18271', normal, compile_fail, [''])
test('NativeSourceTableWrong',
     extra_files(['../should_compile/ClosedTableLibrary.hs']),
     multimod_compile_fail,
     ['NativeSourceTableWrong', '-v0 -fomit-interface-pragmas -fno-write-if-simplified-core'])
test('NativeIndexedListContents',
     extra_files(['IndexedPrefix.hs']),
     multimod_compile_fail, ['NativeIndexedListContents', '-v0'])
test('NativeListBoundaryPartial',
     extra_files(['../should_compile/PackedVecLibrary.hs']),
     multimod_compile_fail,
     ['NativeListBoundaryPartial', '-v0 -fomit-interface-pragmas -fno-write-if-simplified-core'])
test('NativeListIndexDiagnostics',
     extra_files(['../should_compile/PackedVecLibrary.hs',
                  'ParameterizedIndexLibrary.hs']),
     multimod_compile_fail,
     ['NativeListIndexDiagnostics', '-v0 -fwrite-source-equations'])
test('NativeSourcePlusRecursion', normal, compile, [''])
test('NativeSourceProductRule',
     extra_files(['../should_compile/PackedVecLibrary.hs']),
     multimod_compile_fail,
     ['NativeSourceProductRule', '-v0 -fomit-interface-pragmas -fno-write-if-simplified-core'])
test('NativeLetMethodRule',
     extra_files(['../should_compile/PackedVecLibrary.hs']),
     multimod_compile_fail,
     ['NativeLetMethodRule', '-v0 -fomit-interface-pragmas -fno-write-if-simplified-core'])
test('NativeSourceLengthFamily', req_th, compile_fail, [''])
test('NativeOpenTermLimit', normal, compile_fail, [''])
retry_chars = extra_files(['RetryCharacters.hs'])
test('NativeOpenRetryWrong', [req_interp, req_rts_linker, only_ways(['normal']), retry_chars],
     multimod_compile_fail,
     ['NativeOpenRetryWrong', '-v0 -fdefer-type-errors -Wno-partial-type-signatures ' + config.ghc_th_way_flags])
test('NativeOpenRetryUnknown', [normal, retry_chars], multimod_compile_fail,
     ['NativeOpenRetryUnknown', '-v0 -fdefer-type-errors -Wno-partial-type-signatures'])
test('NativeOpenRetryGiven', [normal, retry_chars], multimod_compile_fail,
     ['NativeOpenRetryGiven', '-v0 -Wno-partial-type-signatures'])
test('NativeOpenRetryNoGen', [normal, retry_chars], multimod_compile_fail,
     ['NativeOpenRetryNoGen', '-v0 -Wno-partial-type-signatures'])
test('NativeOpenRetrySafe', [normal, retry_chars], multimod_compile_fail,
     ['NativeOpenRetrySafe', '-v0 -Wno-partial-type-signatures'])
test('NativeOpenRetryQuote', [req_th, retry_chars], multimod_compile_fail,
     ['NativeOpenRetryQuote', '-v0 -Wno-partial-type-signatures'])
test('NativeClosedEvalSafe',
     extra_files(['ClosedLengthProducer.hs']),
     multimod_compile_fail, ['NativeClosedEvalSafe', '-v0'])
test('NativeClosedCharWildcard', normal, compile_fail, [''])
test('NativeClosedCharWrong', [req_interp, req_rts_linker, only_ways(['normal'])],
     compile_fail, [config.ghc_th_way_flags])
test('NativeClosedListsWrong',
     [req_interp, req_rts_linker, only_ways(['normal']),
      extra_files(['../should_run/NativeClosedListsLib.hs'])],
     multimod_compile_fail, ['NativeClosedListsWrong', '-v0 ' + config.ghc_th_way_flags])
test('NativeClosedListsBottom',
     [req_interp, req_rts_linker, only_ways(['normal']),
      extra_files(['../should_run/NativeClosedListsLib.hs'])],
     multimod_compile_fail, ['NativeClosedListsBottom', '-v0 ' + config.ghc_th_way_flags])
test('NativeClosedSourceMixed', normal, compile_fail, [''])
for name in ['NativeClosedSourceAmbiguous', 'NativeClosedLengthNoCast', 'NativeClosedResultDictionary']:
    test(name, [req_interp, req_rts_linker, only_ways(['normal'])],
         compile_fail, [config.ghc_th_way_flags])
test('NativeClosedComputedEmpty',
     [req_interp, req_rts_linker, only_ways(['normal']),
      extra_files(['../should_run/NativeClosedListsLib.hs'])],
     multimod_compile_fail, ['NativeClosedComputedEmpty', '-v0 ' + config.ghc_th_way_flags])
test('NativeClosedNestedKind',
     [req_interp, req_rts_linker, only_ways(['normal']),
      extra_files(['../should_run/NativeClosedListsLib.hs'])],
     multimod_compile_fail, ['NativeClosedNestedKind', '-v0 ' + config.ghc_th_way_flags])
test('NativeClosedNestedResultAmbiguous',
     [req_interp, req_rts_linker, only_ways(['normal'])],
     compile_fail, [config.ghc_th_way_flags])
for name in ['NativeClosedNestedResultDictionary', 'NativeClosedNestedResultNoCast']:
    test(name, [req_interp, req_rts_linker, only_ways(['normal']),
                extra_files(['../should_run/NativeClosedSumLib.hs'])],
         multimod_compile_fail, [name, '-v0 ' + config.ghc_th_way_flags])
test('NativeClosedNestedMissing',
     [req_interp, req_rts_linker, only_ways(['normal']),
      extra_files(['../should_run/NativeClosedListsLib.hs', '../should_run/NativeClosedSumLib.hs'])],
     multimod_compile_fail, ['NativeClosedNestedMissing', '-v0 ' + config.ghc_th_way_flags])
for name in ['NativeClosedConstructorAmbiguous', 'NativeClosedConstructorEvidence']:
    test(name, [req_interp, req_rts_linker, only_ways(['normal']),
                extra_files(['../should_run/NativeClosedCompoundListsLib.hs'])],
         multimod_compile_fail, [name, '-v0 ' + config.ghc_th_way_flags])
test('NativeClosedEnumKind',
     [req_interp, req_rts_linker, only_ways(['normal']),
      extra_files(['../should_run/NativeClosedEnumA.hs', '../should_run/NativeClosedEnumB.hs'])],
     multimod_compile_fail, ['NativeClosedEnumKind', '-v0 ' + config.ghc_th_way_flags])
for name in ['NativeClosedLazyParcelKind']:
    test(name, [req_interp, req_rts_linker, only_ways(['normal']),
                extra_files(['LazyParcel.hs'])],
         multimod_compile_fail, [name, '-v0 ' + config.ghc_th_way_flags])
for name in ['NativeClosedIndexedVecEmpty', 'NativeClosedSomeVecAmbiguous']:
    test(name, [req_interp, req_rts_linker, only_ways(['normal']),
                extra_files(['NativeClosedIndexFailures.hs',
                             'IndexedVec.hs'])],
         multimod_compile_fail, [name, '-v0 ' + config.ghc_th_way_flags])
for name in ['NativeClosedIndexedWrongKind', 'NativeClosedIndexedWrongValue']:
    test(name, [req_interp, req_rts_linker, only_ways(['normal']),
                extra_files(['IndexedMark.hs'])],
         multimod_compile_fail, [name, '-v0 ' + config.ghc_th_way_flags])
test('NativeClosedWrongAlternative', [req_interp, req_rts_linker, only_ways(['normal'])],
     compile_fail, [config.ghc_th_way_flags])
test('NativeClosedSaturatedKinds',
     [req_interp, req_rts_linker, only_ways(['normal']),
      extra_files(['../should_run/NativeClosedListsLib.hs'])],
     multimod_compile_fail, ['NativeClosedSaturatedKinds', '-v0 ' + config.ghc_th_way_flags])
for test_name in ['NativeClosedSaturatedUnder', 'NativeClosedSaturatedOver']:
    test(test_name, [req_interp, req_rts_linker, only_ways(['normal'])],
         compile_fail, [config.ghc_th_way_flags])
test('NativeClosedSaturatedMissing',
     [req_interp, req_rts_linker, only_ways(['normal']),
      extra_files(['../should_run/NativeClosedListsLib.hs', '../should_run/NativeClosedSumLib.hs'])],
     multimod_compile_fail, ['NativeClosedSaturatedMissing', '-v0 ' + config.ghc_th_way_flags])
test('NativeClosedSaturatedAmbiguous',
     [req_interp, req_rts_linker, only_ways(['normal']),
      extra_files(['../should_run/NativeClosedSumLib.hs'])],
     multimod_compile_fail, ['NativeClosedSaturatedAmbiguous', '-v0 ' + config.ghc_th_way_flags])
test('NativeClosedNestedStrict',
     [req_interp, req_rts_linker, only_ways(['normal']),
      extra_files(['../should_run/NativeClosedListsLib.hs'])],
     multimod_compile_fail, ['NativeClosedNestedStrict', '-v0 ' + config.ghc_th_way_flags])
test('NativeSplitResult',
     extra_files(['../should_compile/PackedVecLibrary.hs']),
     multimod_compile_fail, ['NativeSplitResult', '-v0 -fomit-interface-pragmas'])
test('NativeSourceLengthEmpty',
     extra_files(['../should_compile/PackedVecLibrary.hs']),
     multimod_compile_fail,
     ['NativeSourceLengthEmpty', '-v0 -fomit-interface-pragmas -fno-write-if-simplified-core'])
test('NativeTypeNumeralWrong',
     extra_files(['../should_compile/PackedVecLibrary.hs']),
     multimod_compile_fail,
     ['NativeTypeNumeralWrong', '-v0 -fomit-interface-pragmas -fno-write-if-simplified-core'])
test('NativeMethodGiven',
     extra_files(['../should_compile/PackedVecLibrary.hs']),
     multimod_compile_fail,
     ['NativeMethodGiven', '-v0 -fdefer-type-errors -Wno-simplifiable-class-constraints -fomit-interface-pragmas'])
test('NativeClosedSumMissing',
     [req_interp, req_rts_linker, only_ways(['normal']),
      extra_files(['../should_run/NativeClosedSumLib.hs'])],
     multimod_compile_fail,
     ['NativeClosedSumMissing', '-v0 ' + config.ghc_th_way_flags])
test('NativeClosedSumLocal',
     [req_interp, req_rts_linker, only_ways(['normal']),
      extra_files(['../should_run/NativeClosedSumLib.hs'])],
     multimod_compile_fail,
     ['NativeClosedSumLocal', '-v0 ' + config.ghc_th_way_flags])
test('NativeClosedSumHidden',
     [req_interp, req_rts_linker, only_ways(['normal']),
      extra_files(['../should_run/NativeClosedSumLib.hs'])],
     multimod_compile_fail,
     ['NativeClosedSumHidden', '-v0 ' + config.ghc_th_way_flags])
test('NativeClosedSumAmbiguous',
     [req_interp, req_rts_linker, only_ways(['normal']),
      extra_files(['../should_run/NativeClosedSumLib.hs'])],
     multimod_compile_fail,
     ['NativeClosedSumAmbiguous', '-v0 ' + config.ghc_th_way_flags])

for name in ['NativeClosedComputedSiblingsAmbiguous', 'NativeClosedComputedSiblingsMismatch']:
    test(name, [req_interp, req_rts_linker, only_ways(['normal'])],
         compile_fail, [config.ghc_th_way_flags])

test('NativeClosedCallbackKinds',
     [req_interp, req_rts_linker, only_ways(['normal']),
      extra_files(['../should_run/NativeClosedCallbackLib.hs'])],
     multimod_compile_fail, ['NativeClosedCallbackKinds', '-v0 ' + config.ghc_th_way_flags])

test('NativePercentArrowQuoteUnknown', [req_th, only_ways(['normal'])],
     compile_fail, ['-fdiagnostics-show-caret'])

test('ThReifyFamilyKindMismatch',
     [req_th, req_interp, req_rts_linker, only_ways(['normal'])],
     compile_fail, [config.ghc_th_way_flags])

test('NativeTypeCaseRetainedReify', [req_th, only_ways(['normal'])],
     compile_fail, ['-fdiagnostics-show-caret ' + config.ghc_th_way_flags])
test('NativeNestedSumCaptureWrong', normal, compile_fail, [''])
test('NativeIrredIndexEvidence', normal, compile_fail, [''])
test('NativeFamilyIndexEvidence', normal, compile_fail, [''])
test('NativeRetainedSumInference', normal, compile_fail, [''])
test('NativeIndexOperandFamily', normal, compile_fail, [''])
test('NativeExprSigWrongReceiver', normal, compile_fail, [''])
test('NativeRetainedSecondColumn', normal, compile_fail, [''])
test('NativeRetainedSecondGuard', normal, compile_fail, ['-Werror=incomplete-patterns'])
test('NativeRetainedTypeDomain', normal, compile, [''])
test('NativeRetainedTypeWitnessMismatch', normal, compile_fail, [''])
test('NativeRetainedTypeOperandContext', normal, compile_fail, [''])
test('NativeRetainedTypeWitnessSynthesis', normal, compile_fail, [''])
test('NativeNestedSumRecursiveAlias', normal, compile_fail, [''])
test('NativeNestedSumFamilyReturn', normal, compile_fail, [''])
test('NativeNullaryForwardingLoop', normal, compile_fail, [''])
test('NativeModifierPolymorphicKind', normal, compile_fail, [''])
test('DependentHoleFits', normal, compile_fail, ['-fno-show-provenance-of-hole-fits -frefinement-level-hole-fits=2 -fabstract-refinement-hole-fits -dsuppress-uniques'])
test('DepComposeAbstractHoleFit', normal, compile_fail, ['-frefinement-level-hole-fits=2 -fabstract-refinement-hole-fits'])
test('RetainedAppHoles', normal, compile_fail, ['-fno-show-provenance-of-hole-fits -dsuppress-uniques'])
test('NativeCalledHoleNoPanic', normal, compile_fail, ['-fno-show-valid-hole-fits'])
test('NativeHoleLaterSignedFit', normal, compile_fail, ['-fno-show-provenance-of-hole-fits'])
test('NativeEarlyHoleLaterSignedFit', normal, compile_fail, ['-fno-show-provenance-of-hole-fits'])
test('NativeSourceTypeAppFail', normal, compile_fail, [''])
test('NativeClosedFunDepTermVarFixpoint', normal, compile_fail, [''])
test('NativeNonPositiveFail', normal, compile_fail, ['-Werror=non-positive-datatypes'])
test('NativeNonPositiveHiddenFail',
     extra_files(['NativeNonPositiveHiddenProvider.hs']),
     multimod_compile_fail, ['NativeNonPositiveHiddenFail', '-v0 -Werror=non-positive-datatypes'])
test('NativeTotalityFail', normal, compile_fail, ['-Werror=non-total'])
test('NativeTotalityCoverageFail', normal, compile_fail, ['-Werror=non-total-bindings'])
test('NativeTotalityRejected', normal, compile_fail, ['-Werror=non-total'])
test('NativeTotalityRuleFail', normal, compile_fail, ['-Werror=non-total-bindings'])
test('NativeTotalityTerminating', normal, compile_fail, ['-Werror=terminating-pragmas'])
test('NativeTotalityImports',
     extra_files(['NativeTotalityImportsProv.hs', 'NativeTotalityImportsPlain.hs',
                  'NativeTotalityImportsBoot.hs', 'NativeTotalityImportsBoot.hs-boot']),
     multimod_compile_fail, ['NativeTotalityImports', '-v0'])
test('NativeLargeElimCatchAllStuck', normal, compile_fail, [''])
test('NativeClosedFusedRule', [req_interp, req_rts_linker, only_ways(['normal']), extra_files(['NativeClosedFusedRuleLib.hs'])], multi_compile_fail, [None, [('NativeClosedFusedRuleLib.hs', '')], '-O1 -fenable-rewrite-rules -fno-omit-interface-pragmas -fno-ignore-interface-pragmas -fno-worker-wrapper -fno-write-if-simplified-core ' + config.ghc_th_way_flags])
test('NativeOpenPairLinkable', [req_interp, req_rts_linker, only_ways(['normal']), extra_files(['../should_run/NativeOpenPairLinkableAux.hs', '../should_run/NativeOpenPairLinkableWorker.hs', 'NativeOpenPairLinkableMixed.hs'])], multimod_compile_fail, ['NativeOpenPairLinkable', '-v0 -fenable-rewrite-rules -fno-omit-interface-pragmas -fno-write-if-simplified-core ' + config.ghc_th_way_flags])
closed_rule_files = ['NativeClosedRuleNat.hs', 'NativeClosedRuleId.hs', 'NativeClosedRuleName.hs',
                     'NativeClosedRuleOrphan.hs', 'NativeClosedRuleWrap.hs', 'NativeClosedRuleHelper.hs']
test('NativeClosedCallRule',
     [req_interp, req_rts_linker, only_ways(['normal']), extra_files(closed_rule_files)],
     multimod_compile_fail, ['NativeClosedCallRule', '-v0 -O1 ' + config.ghc_th_way_flags])
test('NativeClosedCallRuleInline',
     [req_interp, req_rts_linker, only_ways(['normal']), extra_files(closed_rule_files)],
     multimod_compile_fail, ['NativeClosedCallRuleInline', '-v0 -O1 ' + config.ghc_th_way_flags])
test('NativeClosedCallRuleLocal',
     [req_interp, req_rts_linker, only_ways(['normal']), extra_files(closed_rule_files)],
     multimod_compile_fail, ['NativeClosedCallRuleLocal', '-v0 -O1 ' + config.ghc_th_way_flags])
test('NativeTypeVariableSomeFail', normal, compile_fail, [''])
test('NativeIdentityRuleLocalO1', normal, compile_fail, ['-O1'])
test('NativeIdentityRuleImportedO1',
     [extra_files(['NativeIdentityRuleO1Prov.hs'])],
     multimod_compile_fail, ['NativeIdentityRuleImportedO1', '-v0 -O1'])
test('NativeNewtypeRetainedFieldMatch', normal, compile_fail, [''])
test('NativeNewtypeRetainedFieldCase', normal, compile_fail, [''])
test('NativeNewtypeRetainedFieldIface',
     [extra_files(['NativeNewtypeRetainedFieldIfaceProv.hs'])],
     multimod_compile_fail, ['NativeNewtypeRetainedFieldIface', '-v0'])
test('NativeNewtypeRetainedSig', normal, compile_fail, [''])
test('NativeNewtypeNestedRetained', normal, compile_fail, [''])
test('NativeOpaqueUncertifiedCallsFail', normal, compile_fail, [''])
test('LocalClosedEvalHint', normal, compile_fail, ['-O0'])
test('NativeOpenTypeOperandsStuck', normal, compile_fail, [''])
test('NativeClosedCallRuleOperand',
     [req_interp, req_rts_linker, only_ways(['normal']), extra_files(closed_rule_files)],
     multimod_compile_fail, ['NativeClosedCallRuleOperand', '-v0 -O1 ' + config.ghc_th_way_flags])
test('NativeClosedCallRuleCallback',
     [req_interp, req_rts_linker, only_ways(['normal']), extra_files(closed_rule_files)],
     multimod_compile_fail, ['NativeClosedCallRuleCallback', '-v0 -O1 ' + config.ghc_th_way_flags])
test('NativeClosedCallRuleImporter',
     [req_interp, req_rts_linker, only_ways(['normal']),
      extra_files(closed_rule_files + ['NativeClosedRuleProof.hs'])],
     multimod_compile_fail, ['NativeClosedCallRuleImporter', '-v0 -O1 ' + config.ghc_th_way_flags])
test('NativeClosedCallPartialTableWrong',
     [req_interp, req_rts_linker, only_ways(['normal']),
      extra_files(['../should_run/NativeClosedCallPartialTableProv.hs'])],
     multimod_compile_fail, ['NativeClosedCallPartialTableWrong', '-v0'])
test('NativeClosedComputedPair', [req_interp, req_rts_linker, only_ways(['normal']), extra_files(['../should_run/ComputedPair.hs', '../should_run/ComputedPairProof.hs', '../should_run/PairProjection.hs', 'NativeClosedComputedPairAlias.hs'])], multimod_compile_fail, ['NativeClosedComputedPair', '-v0 -fomit-interface-pragmas -fno-write-if-simplified-core -fenable-rewrite-rules -Wno-inline-rule-shadowing ' + config.ghc_th_way_flags])
test('NativeRetainedFieldLazyPatternFail', normal, compile_fail, [''])
test('NativeTypeRepRetainedIndexFail', normal, compile_fail, [''])
test('NativeForEachForallOrNothingFail', normal, compile_fail, [''])
test('NativeIntLiteralsApartFail', normal, compile_fail, [''])
test('NativeIndexedScrutinisedArgFail', normal, compile_fail, [''])
test('NativeRetainedGivenCongruenceFail', normal, compile_fail, [''])
test('LateConstructorResultKindFail',
     [grep_errmsg(r'(GHC-83605|the result index cannot use this later type binder\.)', [1])],
     compile_fail, [''])
test('NativeRetainedReflGivenFail', normal, compile_fail, [''])
test('NativeRetainedReflGivenCycleFail', normal, compile_fail, [''])
test('NativeUnsupportedOptionFail', normal, compile_fail, ['-fwrite-if-simplified-core'])

# See Note [Exporting function bodies] in GHC.Tc.Gen.SourceTable.
test('NativeBodyExportTypeOnly',
     [extra_files(['../should_compile/NativeBodyExportProv.hs'])],
     multimod_compile_fail, ['NativeBodyExportTypeOnly', '-v0'])
test('NativeBodyExportH2010Fail',
     [extra_files(['../should_compile/NativeBodyExportProv.hs'])],
     multimod_compile_fail, ['NativeBodyExportH2010Fail', '-v0'])
test('NativeBodyExportSyntax', normal, compile_fail, [''])
test('NativeUnsaturatedFamilyNoExt', normal, compile_fail, [''])
test('NativeRetainedNestedListFail', normal, compile_fail, [''])
test('NativeExistsPatSynSpineFail', normal, compile_fail, [''])
test('NativeExistsQualifiedPackFail', normal, compile_fail, [''])
test('NativeExistsQualifiedOpenFail', [only_ways(['normal']), grep_errmsg(r'(GHC-[0-9]{5})', [1])], compile_fail, [''])
test('NativeExistsTierBFail', [only_ways(['normal']), grep_errmsg(r'(GHC-[0-9]{5})', [1])], compile_fail, [''])
test('NativeBodyExportClosedFail',
     [req_interp, req_rts_linker, only_ways(['normal']), extra_files(['../should_run/NativeBodyExportClosedProv.hs'])],
     multimod_compile_fail, ['NativeBodyExportClosedFail', '-v0 ' + config.ghc_th_way_flags])
test('NativeCallSpineGivenFail', normal, compile_fail, [''])
# See Note [Nested contexts in constructor signatures without DependentTypes]
# in GHC.Rename.Module.
test('GadtNestedContextStock', normal, compile_fail, [''])
test('H98NestedForallStock', normal, compile_fail, [''])
test('NativeTableLocalInstanceFail', normal, compile_fail, [''])
test('NativeTableLocalInstanceOverlap', normal, compile_fail, [''])
test('NativeTableLocalInstanceNoDT', normal, compile_fail, [''])
test('RetainedFieldTelePredFail', normal, compile_fail, [''])
test('RetainedFieldEqCoerceFail', normal, compile_fail, [''])
test('RetainedFieldEqPromoteFail', normal, compile_fail, [''])
test('DependentPromoteRetainedTeleFail', normal, compile_fail, [''])
test('RetainedFieldEqPrimSigFail', normal, compile_fail, [''])
test('TerminatingMissing', normal, compile_fail, [''])
test('TerminatingLoop', normal, compile_fail, ['-freduction-depth=20'])
test('TerminatingStlcEvalMissing', normal, compile_fail, [''])
test('EarlyClosureHelperRule', normal, compile_fail, ['-O1'])
test('LateConstructorResultWrong',
     [extra_files(['../should_run/LateConstructorResultTypes.hs']),
      grep_errmsg(r'(LateConstructorResultWrong\.hs:\d+:\d+: \[GHC-83865\]|Couldn.t match type)',
                  [1])],
     multimod_compile_fail, ['LateConstructorResultWrong', ''])
test('RetainedResultTransportWrong',
     [extra_files(['../should_run/RetainedResultTransportTypes.hs']),
      grep_errmsg(r'(RetainedResultTransportWrong\.hs:\d+:\d+: \[GHC-83865\]|Couldn.t match type)',
                  [1])],
     multimod_compile_fail, ['RetainedResultTransportWrong', ''])
test('RetainedFieldLateTyPatFail', normal, compile_fail, [''])
test('RetainedFieldReqArityFail', normal, compile_fail, [''])
test('HasochismUnorderedList',
     [extra_files(['../should_run/HasochismOrderedList.hs']),
      grep_errmsg(r'(GHC-39999|LeN \(S Z\) Z)', [1])],
     multimod_compile_fail, ['HasochismUnorderedList', ''])
test('NativePreludeUserRule',
     extra_files(['NativePreludeUserRuleProv.hs']),
     multimod_compile_fail, ['NativePreludeUserRule', '-v0 -O1'])
test('NativePreludeBuildRule',
     extra_files(['NativePreludeBuildRuleProv.hs']),
     multimod_compile_fail, ['NativePreludeBuildRule', '-v0 -O1'])
test('NativePreludeLocalBuildRule', normal, compile_fail, ['-O1'])
test('NativeClosedCallBuildRule', normal, compile_fail, ['-O1'])
test('NativeClosedCallBuildRuleImported',
     extra_files(['NativePreludeBuildRuleProv.hs']),
     multimod_compile_fail, ['NativeClosedCallBuildRuleImported', '-v0 -O1'])
test('NativeReflectAccumLitRule', normal, compile_fail, ['-O1'])
test('ClosedEvalRetainedBinderFail',
     [extra_files(['ClosedEvalRetainedBinderFailDefs.hs'])],
     multimod_compile_fail, ['ClosedEvalRetainedBinderFail', '-v0 -O0'])
test('TotalityTerminatingSafeFail',
     [extra_files(['TotalityTerminatingSafeFailProv.hs'])],
     multimod_compile_fail, ['TotalityTerminatingSafeFail', '-v0 -fwrite-interface -fwrite-totality -Werror=non-total -Werror=terminating-pragmas'])
test('TotalityWellFoundedAccFail', normal, compile_fail, ['-Werror=non-total'])
test('TotalityHoRecSoundnessFail', normal, compile_fail, [''])
test('TotalitySoundnessBypassesFail',
     [grep_errmsg(r'(Binding .boom(?:List|AppDo|Line). has a TOTAL pragma, but could not be verified as total)', [1])],
     compile_fail, [''])
test('TotalityPragmasFail', normal, compile_fail, [''])
test('TotalityPartialCallerFail', normal, compile_fail, ['-Werror=non-total'])
test('TotalityInstancesFail',
     [extra_files(['TotalityInstancesFailUnchecked.hs'])],
     multimod_compile_fail, ['TotalityInstancesFail', '-v0'])
test('TotalityDependentMatchFail', normal, compile_fail, ['-Werror=non-total'])
test('CheckZappedRednFail', normal, compile_fail, ['-O0 -dcore-lint'])
test('RetainedAppBracesParseFail', normal, compile_fail, [''])
test('DataFamilyDepMatchWrongBranch', normal, compile_fail, [''])
test('PromotedRetainedStrictFail', normal, compile_fail, [''])
test('DependentUninterpMismatchFail',
     [only_ways(['normal']), grep_errmsg(r'Couldn.t match type')],
     compile_fail, ['-O0'])
test('NativePromoteClassMissingInst', [grep_errmsg(r'(GHC-39999)', [1])], compile_fail, [''])
test('NativePromoteClassWrongLen', [grep_errmsg(r'(GHC-83865)', [1])], compile_fail, [''])
test('NativePromoteClassUncertified', [grep_errmsg(r'(GHC-83865)', [1])], compile_fail, [''])
test('NativePromoteClassGivenShadow', [grep_errmsg(r'(GHC-83865)', [1])], compile_fail, ['-Wno-simplifiable-class-constraints'])
test('NativePromoteClassSuperShadow', [grep_errmsg(r'(GHC-83865)', [1])], compile_fail, ['-Wno-simplifiable-class-constraints'])
test('UninterpDepFunFailKind', [grep_errmsg(r'(GHC-[0-9]{5})', [1])], compile_fail, [''])
test('UninterpDepFunFailIndexMismatch', [grep_errmsg(r'(GHC-[0-9]{5})', [1])], compile_fail, [''])
test('PatSynVisForAllFailArity', [grep_errmsg(r'(\[GHC-[0-9]{5}\])', [1])], compile_fail, [''])
test('PatSynVisForAllFailNoSig', [grep_errmsg(r'(\[GHC-[0-9]{5}\])', [1])], compile_fail, [''])
test('PatSynVisForAllFailUnboundEx', [grep_errmsg(r'(\[GHC-[0-9]{5}\])', [1])], compile_fail, [''])
test('PatSynVisForAllFailInfix', [grep_errmsg(r'(\[GHC-[0-9]{5}\])', [1])], compile_fail, [''])
test('PatSynVisForAllFailRecord', [grep_errmsg(r'(\[GHC-[0-9]{5}\])', [1])], compile_fail, [''])
test('PatSynVisForAllFailMismatch', [grep_errmsg(r'(\[GHC-[0-9]{5}\])', [1])], compile_fail, [''])
test('PatSynVisForAllFailMissingVisTyArg', [grep_errmsg(r'(\[GHC-[0-9]{5}\])', [1])], compile_fail, [''])
test('PatSynVisForAllFailVisTyArgBoundAsTerm', [grep_errmsg(r'(\[GHC-[0-9]{5}\])', [1])], compile_fail, [''])
test('DependentUnliftedKindsMismatch',
     [only_ways(['normal']), grep_errmsg(r'(GHC-[0-9]{5})', [1])],
     compile_fail, [''])
test('DependentPromotedLiteralsFail',
     [only_ways(['normal']), grep_errmsg(r'(GHC-[0-9]{5})', [1])],
     compile_fail, [''])
test('VisibleClassVarsNoExt', [grep_errmsg(r'(GHC-94426)', [1])], compile_fail, [''])
test('VisibleClassVarsOutsideClass', [grep_errmsg(r'(GHC-87866)', [1])], compile_fail, [''])
test('VisibleClassVarsBadHeader', [grep_errmsg(r'(\[GHC-86267\])', [1])], compile_fail, [''])
test('VisibleClassVarsDepOrder', [grep_errmsg(r'(\[GHC-86267\])', [1])], compile_fail, [''])
test('VisibleClassVarsBadInst', [grep_errmsg(r'(\[GHC-86267\])', [1])], compile_fail, [''])
test('VisibleClassVarsBadCall', [grep_errmsg(r'(GHC-95781)', [1])], compile_fail, [''])
test('VisibleClassVarsBadDefaultSig', [grep_errmsg(r'(\[GHC-86267\])', [1])], compile_fail, [''])
test('TypeableUnliftedKindFail', [only_ways(['normal']), grep_errmsg(r'(GHC-39999)', [1])], compile_fail, [''])
test('HomEqRuleHetWanted', [grep_errmsg(r'(GHC-53522)', [1])], compile_fail, ['-Werror=rule-lhs-equalities'])
test('HomEqQCHetWanted', [grep_errmsg(r'(GHC-18872)', [1])], compile_fail, [''])
test('NativePromoteClassCrossImplShadow', [grep_errmsg(r'(GHC-83865)', [1])], compile_fail, [''])
test('VisibleClassVarsBootMismatch',
     [extra_files(['VisibleClassVarsBootMismatch.hs', 'VisibleClassVarsBootMismatch.hs-boot', 'VisibleClassVarsBootMismatch_aux.hs']),
      grep_errmsg(r'(GHC-15843)', [1])],
     multimod_compile_fail, ['VisibleClassVarsBootMismatch_aux.hs', '-v0'])
test('VisibleClassVarsDepTypesNoExt', [grep_errmsg(r'(GHC-94426)', [1])], compile_fail, [''])
test('BareTopLevelConstantWithheldFail',
     [only_ways(['normal']), extra_files(['BareTopLevelConstantWithheldFailDef.hs']), grep_errmsg(r'(GHC-[0-9]{5})', [1])],
     multimod_compile_fail, ['BareTopLevelConstantWithheldFail', '-v0 -O2'])
test('OpenTypeEvalO0WithheldFail',
     [only_ways(['normal']), extra_files(['OpenTypeEvalO0WithheldFailDef.hs']), grep_errmsg(r'(GHC-[0-9]{5})', [1])],
     multimod_compile_fail, ['OpenTypeEvalO0WithheldFail', '-v0 -O0'])
test('BareTopLevelConstantNonTotalFail',
     [only_ways(['normal']), grep_errmsg(r'(GHC-[0-9]{5})', [1])],
     compile_fail, ['-freduction-depth=20'])
test('UnverifiedUserRuleLocalFail',
     [only_ways(['normal']), grep_errmsg(r'(GHC-[0-9]{5})', [1])],
     compile_fail, ['-O2'])
test('LocalOrdDefaultRule',
     [only_ways(['normal']), grep_errmsg(r'(GHC-[0-9]{5})', [1])],
     compile_fail, ['-O2'])
test('ScopedGadtWrongEvidence',
     [extra_files(['../should_run/NativeScopedRigidHeaderProvider.hs']),
      grep_errmsg(r'(GHC-[0-9]{5})', [1])],
     multimod_compile_fail, ['ScopedGadtWrongEvidence', '-v0'])
test('UnverifiedUserRuleTransitiveFail',
     [only_ways(['normal']), grep_errmsg(r'(GHC-[0-9]{5})', [1])],
     compile_fail, ['-O2'])
test('NativePromoteClassPolySubShadow', [grep_errmsg(r'(GHC-83865)', [1])], compile_fail, ['-Wno-simplifiable-class-constraints'])
test('NativePromoteClassPolyUncertSub', [grep_errmsg(r'(GHC-83865)', [1])], compile_fail, [''])
test('NativePromoteClassMultiAmbig', [grep_errmsg(r'(GHC-83605)', [1])], compile_fail, [''])
test('NativePromoteClassMultiWrongLen', [grep_errmsg(r'(GHC-83865)', [1])], compile_fail, [''])
test('NativePromoteClassSubMismatch',
     [extra_files(['NativePromoteClassSubMismatchProvider.hs']), grep_errmsg(r'(GHC-83865)', [1])],
     multimod_compile_fail, ['NativePromoteClassSubMismatch', '-v0'])
test('DepFunMultDictMapFail', [grep_errmsg(r'(GHC-39999)', [1])], compile_fail, ['-dcore-lint'])
test('ConstrainedFamSuperclassFail', [grep_errmsg(r'(GHC-90647)', [1])], compile_fail, [''])
test('ConstrainedFamDerivingFail', [grep_errmsg(r'(GHC-39999)', [1])], compile_fail, [''])
test('DataFamInstPromotedCoVarFail', [only_ways(['normal']), grep_errmsg(r'(GHC-83605)', [1])], compile_fail, [''])
test('TypeableConstraintKindFail', [only_ways(['normal']), grep_errmsg(r'(GHC-39999)', [1])], compile_fail, [''])
test('NegZeroIfacePprFail', [only_ways(['normal']), grep_errmsg(r'(Expected: Proxy \(-0\.0\))', [1])], compile_fail, [''])
test('LinearDepCaseDupFail', [grep_errmsg(r'(GHC-18872)', [1])], compile_fail, [''])
test('HandWrittenEqNoFabricateFail',
     [only_ways(['normal']), extra_files(['HandWrittenEqNoFabricateFailProv.hs']),
      grep_errmsg(r'(GHC-[0-9]{5})', [1])],
     multimod_compile_fail, ['HandWrittenEqNoFabricateFail', '-v0 -O0'])
test('LocalInstWorkerRuleFail',
     [only_ways(['normal']), grep_errmsg(r'(GHC-[0-9]{5})', [1])],
     compile_fail, ['-O1'])
test('LoopingUserRuleFail',
     [only_ways(['normal']), grep_errmsg(r'(GHC-[0-9]{5})', [1])],
     compile_fail, ['-O2'])
test('MutualCycleRuleFail',
     [only_ways(['normal']), grep_errmsg(r'(GHC-[0-9]{5})', [1])],
     compile_fail, ['-O2'])
test('WithheldBodyCallbackFail',
     [only_ways(['normal']), extra_files(['WithheldBodyCallbackFailDef.hs']),
      grep_errmsg(r'(GHC-[0-9]{5})', [1])],
     multimod_compile_fail, ['WithheldBodyCallbackFail', '-v0 -O1'])
test('ImportedAliasRuleFail',
     [only_ways(['normal']), extra_files(['ImportedAliasRuleFailProv.hs']),
      grep_errmsg(r'(GHC-[0-9]{5})', [1])],
     multimod_compile_fail, ['ImportedAliasRuleFail', '-v0 -O1'])
test('TotalityPositivityHolesFail',
     [grep_errmsg(r'(Datatype .(?:Loop|ExistsLoop|R|Bad|Evil). is not strictly positive)', [1])],
     compile_fail, ['-Werror=non-positive-datatypes'])
test('TotalityHigherOrderPositivityFail',
     [grep_errmsg(r'(Datatype .(?:BadNegCont|BadSelfApp|BadApplyEq|BadWrappedCompound|BadRiskyTheta|BadHigherKindList). is not strictly positive)', [1])],
     compile_fail, ['-Werror=non-positive-datatypes'])
test('TotalitySoundnessHolesFail',
     [grep_errmsg(r'(Binding .(?:defaultPartialBypass|aliasBypass|addrPrimBypass|ruleClassOpBypass|largeElimCallBypass). has a TOTAL pragma, but could not be verified as total)', [1])],
     compile_fail, ['-O1'])
test('TotalityBadTagToEnumFail',
     [grep_errmsg(r'(Binding .(?:badIsTrue|badTagToEnum). has a TOTAL pragma, but could not be verified as total)', [1])],
     compile_fail, ['-O0'])
test('TotalityMutualEqCycleFail',
     [grep_errmsg(r'(Binding .(?:badEqA|badEqB|badSwapA|badSwapB). has a TOTAL pragma, but could not be verified as total)', [1])],
     compile_fail, ['-O0'])
test('TotalityAbsBindsJoinFail',
     [grep_errmsg(r'(Binding .(?:badSelfRecEscape|badTopEscape|badPolyNonDec|badRefutableDo|badNestedRefutableDo). has a TOTAL pragma, but could not be verified as total)', [1])],
     compile_fail, ['-O0 -Werror=non-total'])
test('TotalityParametricCallbacksFail',
     [grep_errmsg(r'(Binding .(?:badEndo|badProducer|badNewtypeLoop|badFreshList|badGadtSneaky|badTypeable|badPartialComb|badTrulyPartialComb|badScanLike|badNonTotalComb|badUnderAppliedCb). has a TOTAL pragma, but could not be verified as total)', [1])],
     compile_fail, ['-O0 -Werror=non-total'])
test('VisibleClassVarsWildcardsFail', [grep_errmsg(r'(\[GHC-86267\])', [1])], compile_fail, [''])
test('NativePromotedClassHeaderWrong',
     [extra_files(['../should_run/NativePromotedClassHeaderProvider.hs']),
      grep_errmsg(r'(GHC-[0-9]{5})', [1])],
     multimod_compile_fail, ['NativePromotedClassHeaderWrong', '-v0 -dcore-lint -dstg-lint'])
test('NativeScopedRequiredHeaderAmbiguous',
     [extra_files(['../should_run/NativeScopedRequiredHeaderProvider.hs']),
      grep_errmsg(r'(GHC-[0-9]{5})', [1])],
     multimod_compile_fail, ['NativeScopedRequiredHeaderAmbiguous', '-v0 -dcore-lint -dstg-lint'])
test('NativeScopedRequiredHeaderWrong',
     [extra_files(['../should_run/NativePromotedClassHeaderProvider.hs']),
      grep_errmsg(r'(GHC-[0-9]{5})', [1])],
     multimod_compile_fail, ['NativeScopedRequiredHeaderWrong', '-v0 -dcore-lint -dstg-lint'])
for test_name in ['NativeScopedRigidHeaderAmbiguous', 'NativeScopedRigidHeaderMissing',
                  'NativeScopedRigidHeaderWrong', 'NativeScopedRigidHeaderWrongInferred']:
    test(test_name,
         [extra_files(['../should_run/NativeScopedRigidHeaderProvider.hs']),
          grep_errmsg(r'(GHC-[0-9]{5})', [1])],
         multimod_compile_fail, [test_name, '-v0 -dcore-lint -dstg-lint'])
test('PatSynVisForAllFailTypeNoExt', [grep_errmsg(r'(\[GHC-47007\])', [1])], compile_fail, [''])
test('PatSynVisForAllFailTypeTerm', [grep_errmsg(r'(\[GHC-70206\])', [1])], compile_fail, [''])
test('PatSynVisForAllLateAmbiguous', [grep_errmsg(r'(\[GHC-83607\])', [1])], compile_fail, [''])
test('PatSynVisForAllLateContext', [grep_errmsg(r'(\[GHC-83607\])', [1])], compile_fail, [''])
test('PatSynVisForAllFailDupAt', [grep_errmsg(r'(\[GHC-10498\])', [1])], compile_fail, [''])
test('PatSynVisForAllFailAtNoExt', [grep_errmsg(r'(\[GHC-78249\])', [1])], compile_fail, [''])
test('CseListLitFinalCoreRuleFail',
     [only_ways(['normal']), extra_files(['CseListLitFinalCoreRuleProv.hs']),
      grep_errmsg(r'(\[GHC-83605\])', [1])],
     multimod_compile_fail, ['CseListLitFinalCoreRuleFail', '-v0 -O2 -Wno-inline-rule-shadowing'])

for form, macro in [('If', 'IF'), ('Left', 'LEFT'), ('Right', 'RIGHT'),
                    ('Case', 'CASE'), ('Cases', 'CASES'),
                    ('OrderedCases', 'ORDERED_CASES')]:
    test('NativePromotedSugarWrong' + form,
         [only_ways(['normal']), extra_files(['NativePromotedSugarWrong.hs']),
          use_specs({'stderr': 'NativePromotedSugarWrong.stderr'}),
          grep_errmsg(r'(GHC-[0-9]{5})', [1])],
         multimod_compile_fail, ['NativePromotedSugarWrong', '-DWRONG_' + macro])

test('NativeAppliedLambdaUnusedKind',
     [only_ways(['normal']), grep_errmsg(r'(GHC-[0-9]{5})', [1])],
     compile_fail, [''])

test('NativePromotedSugarWrongCaseArity',
     [only_ways(['normal']), extra_files(['NativePromotedSugarWrong.hs']),
      grep_errmsg(r'(Type-level lambda-cases alternatives must have the same positive arity\.)', [1])],
     multimod_compile_fail, ['NativePromotedSugarWrong', '-DWRONG_CASE_ARITY'])

test('NativePromotedSugarDisabled',
     [only_ways(['normal']),
      grep_errmsg(r'(NativePromotedSugarDisabled\.hs:4:[0-9]+:|Type-level if requires -XDependentTypes\.)', [1])],
     compile_fail, [''])
test('NativePromotedSugarNoLambdaCase',
     [only_ways(['normal']), grep_errmsg(r'(GHC-[0-9]{5})', [1])],
     compile_fail, [''])

test('NativePromotedSugarIfSemis',
     [only_ways(['normal']), grep_errmsg(r'(\[GHC-[0-9]{5}\])', [1])],
     compile_fail, [''])

for form, macro in [('Range', 'RANGE'), ('Comprehension', 'COMPREHENSION'),
                    ('NeutralGuard', 'NEUTRAL_GUARD')]:
    test('NativePromotedListSugarWrong' + form,
         [only_ways(['normal']), extra_files(['NativePromotedListSugarWrong.hs']),
          use_specs({'stderr': 'NativePromotedSugarWrong.stderr'}),
          grep_errmsg(r'(GHC-[0-9]{5})', [1])],
         multimod_compile_fail, ['NativePromotedListSugarWrong', '-DWRONG_' + macro])

test('NativePromotedNestedComprehensionDefault',
     [only_ways(['normal']), grep_errmsg(r'(GHC-[0-9]{5})', [1])],
     compile_fail, [''])

test('NativeMillerCapturedEtaOrder',
     [grep_errmsg(r'(\[GHC-25897\]|In the expression: Refl)', [1])],
     compile_fail, [''])
test('NativeNegativeNumeralWrong',
     [req_interp, req_rts_linker, only_ways(['normal']),
      extra_files(['../should_run/SignedNumeral.hs']),
      grep_errmsg(r"(Couldn.t match type .2. with .3.)", [1])],
     multimod_compile_fail, ['NativeNegativeNumeralWrong', config.ghc_th_way_flags])

test('TypeLambdaWrongDependentKind', [grep_errmsg(r'(GHC-83865)', [1])], compile_fail, [''])
test('TypeLambdaInferredWrongArgument', [grep_errmsg(r'(GHC-83865)', [1])], compile_fail, [''])

test('OpenRegisteredNumeralOutOfBounds',
     [extra_files(['../should_compile/OpenRegisteredNumerals.hs']),
      grep_errmsg(r'(GHC-64725|Fin literal out of bounds)', [1])],
     multimod_compile_fail, ['OpenRegisteredNumeralOutOfBounds', '-v0'])
test('OpenRegisteredNumeralUnmatched',
     [grep_errmsg(r'(GHC-83865)', [1])], compile_fail, [''])
test('NativeOverloadedTextWrong', [grep_errmsg(r"(Couldn't match type)", [1])],
     compile_fail, ['-package text'])
test('NativePolymorphicNegativeNumeralWrong',
     [only_ways(['normal']), grep_errmsg(r"(Couldn't match type)", [1]),
      extra_files(['../should_compile/NativePolymorphicNegativeNumeralProvider.hs'])],
     multimod_compile_fail, ['NativePolymorphicNegativeNumeralWrong', '-v0 -fno-zap-coercions'])
test('ClosedEvalNestedNumeralWrong',
     [only_ways(['normal']), grep_errmsg(r'(GHC-83865)', [1]),
      extra_files(['../should_compile/ClosedEvalNestedNumeralProvider.hs'])],
     multimod_compile_fail, ['ClosedEvalNestedNumeralWrong', '-v0'])
