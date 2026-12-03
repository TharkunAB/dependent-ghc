test('NatInductionCertificate',
     [req_host_target_ghc, only_ways(['normal']),
      extra_run_opts(f'"{config.libdir}" NatProducer.hs'),
      extra_files(['NatCertificate.hs', 'NatProducer.hs'])],
     multimod_compile_and_run, ['NatInductionCertificate', '-package ghc'])

test('NativeNatTransportEntry',
     [req_host_target_ghc, unless(have_ncg(), skip), only_ways(['normal']),
      extra_run_opts(f'"{config.libdir}"'),
      extra_files(['NativeNatSchema.hs', 'NativeNatTransportDecl.hs',
                   'NativeNatTransportDecl.hs-boot', 'NativeNatTransportGraph.hs'])],
     compile_and_run, ['-package ghc'])

test('NatNativeInterface',
     [req_host_target_ghc, req_process, unless(opsys('linux') and have_ncg(), skip),
      only_ways(['normal']),
      extra_files(['NatNativeInterface.sh', 'NatNativeModule.hs',
                   'NativeNatSchema.hs', 'NativeNatProvider.hs-boot',
                   '../../../../docs/dependent-haskell/examples/native-nat-transport/NatTransportFromSource.hs',
                   'NatNativeDemand.hs', 'NatNativeRebind.hs', 'NatNativeModeClient.hs'])],
     run_command,
     [f'"{config.compiler}" --make -v0 -package ghc NatNativeModule.hs -o producer '
      f'&& bash NatNativeInterface.sh "{config.compiler}" "{config.ghc_pkg}" "{config.libdir}" ./producer'])
