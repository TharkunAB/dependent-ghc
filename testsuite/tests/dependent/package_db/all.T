test('DepInstalledBootIfaceDb',
     [req_host_target_ghc, req_interp, req_rts_linker, only_ways(['normal']),
      extra_files(['installed_boot_db', '../should_run/OpenMapWorker.hs',
                   '../should_run/InstalledNotSource.hs',
                   '../should_run/InstalledNotProof.hs',
                   '../should_run/PreludePairExport.hs',
                   '../should_run/NativeOpenInstalledPair.hs',
                   '../should_run/NativeOpenInstalledPair.stdout',
                   '../should_run/InstalledStagedPair.hs',
                   '../should_run/WrongRigidPair.hs',
                   '../should_run/WrongGroundPair.hs',
                   '../should_run/WrongPairNamespace.hs',
                   '../should_run/WrongPairRule.hs'])],
     makefile_test, ['DepInstalledBootIfaceDb'])

test('DepHoleFitsPackageDb',
     [req_host_target_ghc, req_interp, only_ways(['normal']),
      extra_files(['package_hole_fits'])],
     makefile_test, ['DepHoleFitsPackageDb'])

test('DepInstalledProofRecomp',
     [req_host_target_ghc, only_ways(['normal']), extra_files(['installed_proof'])],
     makefile_test, ['DepInstalledProofRecomp'])

test('DepInstalledProofIncremental',
     [req_host_target_ghc, unless(ghc_dynamic(), skip), only_ways(['normal']),
      extra_files(['installed_proof'])],
     makefile_test, ['DepInstalledProofIncremental'])

test('DepInstalledProofPatSyn',
     [req_host_target_ghc, only_ways(['normal'])],
     makefile_test, ['DepInstalledProofPatSyn'])

test('DepInstalledProofClosedEval',
     [req_host_target_ghc, req_interp, req_rts_linker,
      unless(ghc_dynamic(), skip), when(opsys('mingw32'), skip),
      only_ways(['normal'])],
     makefile_test, ['DepInstalledProofClosedEval'])

test('DepPackageFacadeDb',
     [req_host_target_ghc, only_ways(['normal']),
      extra_files(['package_facade_db', '../should_run/PackedVecLibrary.hs',
                   '../should_run/RetainedCharVector.hs',
                   '../should_run/RetainedCharLength.hs',
                   '../should_run/RetainedCharProjection.hs'])],
     makefile_test, ['DepPackageFacadeDb'])
