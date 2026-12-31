test('avx512_hidden', [only_ways(['normal']), grep_errmsg(r'(Not in scope: .*#.)', [1])],
     compile_fail, [''])

# These checks require the native code generator, but never run the code.
setTestOpts([unless(arch('x86_64') and have_ncg(), skip),
             only_ways(['normal', 'optasm']), extra_ways(['optasm'])])

for name, op, flags in [
    ('no_cd',              'CONFLICT',  '-mavx512f'),
    ('no_bitalg',          'SHUFBIT',   '-mavx512f'),
    ('no_bw',              'SHUFBIT',   '-mavx512bitalg'),
    ('no_gfni',            'MULB',      '-mavx512f'),
    ('no_vbmi2_compress',  'COMPRESSB', '-mavx512bw'),
    ('no_vbmi2_funnel',    'FUNNEL',    '-mavx512bw'),
    ('no_bw_compressb',    'COMPRESSB', '-mavx512vbmi2'),
    ('no_bw_compressw',    'COMPRESSW', '-mavx512vbmi2'),
    ('no_bw_expandb',      'EXPANDB',   '-mavx512vbmi2'),
    ('no_bw_expandw',      'EXPANDW',   '-mavx512vbmi2'),
    ('no_vaes',            'AESENC',    '-mavx512f'),
    ('vaes_no_f',          'AESENC',    '-mvaes'),
    ('tern_range',         'RANGE',     '-mavx512f'),
    ('tern_dynamic',       'DYNAMIC',   '-mavx512f'),
]:
    test('avx512_' + name,
         [extra_files(['Avx512Failure.hs']), grep_errmsg(r'(v\w+# requires .*|512-bit wide .*)', [1])],
         multimod_compile_fail, ['Avx512Failure', '-v0 -fasm -DPROBE_' + op + ' ' + flags])
