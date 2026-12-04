test('DepRecompHomeRules',
     [req_host_target_ghc, req_th, req_interp, req_rts_linker, only_ways(['normal']),
      extra_files(['recomp_home_rules'])],
     makefile_test, ['DepRecompHomeRules'])

test('DepRecompScopedDictionary',
     [req_host_target_ghc, req_th, req_interp, req_rts_linker, only_ways(['normal']),
      extra_files(['recomp_home_rules'])],
     makefile_test, ['DepRecompScopedDictionary'])

test('DepRecompTypeLambda',
     [req_host_target_ghc, req_th, req_interp, req_rts_linker, only_ways(['normal']),
      extra_files(['recomp_home_rules', '../should_run/TypeLambda.hs',
                   '../should_run/NativeTypeLambdaScope.hs',
                   '../should_run/SchemaColumns.hs'])],
     makefile_test, ['DepRecompTypeLambda'])

test('DepRecompSourceUpgrade',
     [req_host_target_ghc, req_interp, req_rts_linker, only_ways(['normal']),
      extra_files(['recomp_source_upgrade', '../should_run/CharacterCase.hs',
                   '../should_run/CharacterExport.hs',
                   '../should_run/NativeOpenCharFamily.hs'])],
     makefile_test, ['DepRecompSourceUpgrade'])

test('DepRecompMapRules',
     [req_host_target_ghc, req_interp, req_rts_linker, only_ways(['normal']),
      extra_files(['recomp_source_upgrade', '../should_run/PreludeMapLengthSize.hs',
                   '../should_run/PreludeMapLengthSource.hs',
                   '../should_run/PreludeMapSource.hs',
                   '../should_run/NativeOpenInstalledMapProducer.hs'])],
     makefile_test, ['DepRecompMapRules'])

test('DepRecompLocalOpen',
     [req_host_target_ghc, req_interp, req_rts_linker, only_ways(['normal']),
      extra_files(['recomp_source_upgrade', '../should_run/NativeLocalOpenProducer.hs',
                   '../should_run/NativeLocalOpen.hs'])],
     makefile_test, ['DepRecompLocalOpen'])

test('DepRecompImplicitExistential',
     [req_host_target_ghc, req_interp, req_rts_linker, only_ways(['normal']),
      extra_files(['../should_run/implicit-existential-source'])],
     makefile_test, ['DepRecompImplicitExistential'])

test('DepRecompClosedEval',
     [req_host_target_ghc, req_interp, req_rts_linker, only_ways(['normal']),
      extra_files(['../should_run/NativeClosedReturnedPair.hs',
                   '../should_run/NativeClosedReturnedPairLib.hs'])],
     makefile_test, ['DepRecompClosedEval'])

test('DepRecompClosedProjection',
     [req_host_target_ghc, req_interp, req_rts_linker, only_ways(['normal']),
      extra_files(['recomp_closed_eval', '../should_run/NativeClosedFamilyProjection.hs'])],
     makefile_test, ['DepRecompClosedProjection'])

test('DepRecompClosedNested',
     [req_host_target_ghc, req_interp, req_rts_linker, only_ways(['normal']),
      extra_files(['../should_run/NativeClosedListsLib.hs',
                   '../should_run/NativeOpenRetryLib.hs',
                   '../should_run/NativeClosedNestedDependencies.hs'])],
     makefile_test, ['DepRecompClosedNested'])

test('DepRecompClosedSum',
     [req_host_target_ghc, req_interp, req_rts_linker, only_ways(['normal']),
      extra_files(['../should_run/NativeClosedSumDependencies.hs',
                   '../should_run/NativeClosedSumDependenciesHelper.hs',
                   '../should_run/NativeClosedSumDependenciesInstance.hs'])],
     makefile_test, ['DepRecompClosedSum'])

test('DepRecompClosedOptimised',
     [req_host_target_ghc, req_interp, req_rts_linker, only_ways(['normal']),
      extra_files(['recomp_closed_eval', '../should_run/NativeClosedFamilyProjection.hs'])],
     makefile_test, ['DepRecompClosedOptimised'])
