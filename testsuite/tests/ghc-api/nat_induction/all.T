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
