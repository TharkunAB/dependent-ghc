test('NatInductionCertificate',
     [req_host_target_ghc, only_ways(['normal']),
      extra_run_opts(f'"{config.libdir}" NatProducer.hs'),
      extra_files(['NatCertificate.hs', 'NatProducer.hs'])],
     multimod_compile_and_run, ['NatInductionCertificate', '-package ghc'])
