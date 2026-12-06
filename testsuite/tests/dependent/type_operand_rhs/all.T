test('ReflectedRhs',
     [req_host_target_ghc, only_ways(['normal']), extra_files(['ReflectedRhsProvider.hs'])],
     makefile_test, ['ReflectedRhs'])

test('RhsLayoutArrows', [only_ways(['normal'])], compile_and_run, [''])
test('ReflectedExprForms', [only_ways(['normal'])], compile_and_run, [''])

for name in ['RtaStandaloneArrowWrong', 'ArrowCaseArmAmbiguity',
             'PunnedArrowOperandWrong', 'ReflectedIfWrong',
             'ReflectedSigWrong', 'ReflectedSigInnerWrong',
             'ReflectedTupleSectionWrong', 'ReflectedTupleSectionInferWrong']:
    test(name, grep_errmsg(r'(GHC-[0-9]{5})', [1]), compile_fail, [''])
