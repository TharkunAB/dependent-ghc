test('FinalTableRules',
     [only_ways(['normal']),
      extra_files(['check.sh', 'Function.hs', 'Rule.hs', 'Action.hs', 'Table.hs', 'Proof.hs'])],
     run_command, ['bash check.sh "{compiler}"'])
