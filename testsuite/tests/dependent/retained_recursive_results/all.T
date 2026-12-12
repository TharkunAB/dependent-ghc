test('RetainedRecursiveResults',
     [only_ways(['normal']),
      extra_files(['check.sh', 'RepeatProvider.hs', 'RepeatProof.hs',
                   'RepeatWrongOrder.hs', 'RepeatLoop.hs', 'RepeatRun.hs'])],
     run_command, ['bash check.sh "{compiler}" "{libdir}"'])
