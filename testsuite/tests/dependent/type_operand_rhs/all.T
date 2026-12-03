test('ReflectedRhs',
     [req_host_target_ghc, only_ways(['normal']), extra_files(['ReflectedRhsProvider.hs'])],
     makefile_test, ['ReflectedRhs'])

for name in ['RtaStandaloneArrowWrong', 'ArrowCaseArmAmbiguity',
             'PunnedArrowOperandWrong', 'ReflectedIfWrong']:
    test(name, grep_errmsg(r'(GHC-[0-9]{5})', [1]), compile_fail, [''])
