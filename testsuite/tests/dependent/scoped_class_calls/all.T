test('NativeScopedBinary',
     [only_ways(['normal']), extra_files(['NativeScopedBinaryProvider.hs'])],
     makefile_test, ['NativeScopedBinary'])
