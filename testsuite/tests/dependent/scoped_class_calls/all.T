test('NativeScopedBinary',
     [only_ways(['normal']),
      extra_files(['NativeScopedBinaryProvider.hs', 'NativeScopedBinaryWrong.hs'])],
     makefile_test, ['NativeScopedBinary'])
