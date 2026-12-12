test('RetainedCheckedForward',
     [only_ways(['normal']),
      extra_files(['check.sh', 'Callee.hs', 'Caller.hs', 'Proof.hs',
                   'WrongDomain.hs', 'WrongResult.hs', 'Rules.hs',
                   'WrongOrder.hs', 'OrderRun.hs', 'AllCallee.hs',
                   'AllCaller.hs', 'AllProof.hs', 'DropProof.hs',
                   'AllWrongDomain.hs', 'AllWrongResult.hs'])],
     run_command, ['bash check.sh "{compiler}" "{libdir}"'])
