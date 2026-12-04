TOP=../../..
include $(TOP)/mk/boilerplate.mk
include $(TOP)/mk/test.mk
SHELL = /bin/bash

HC_BASE = '$(TEST_HC)' $(TEST_HC_OPTS) -package-env -

.PHONY: DepInstalledBootIfaceDb DepHoleFitsPackageDb DepPackageFacadeDb

# Cloned ghc-internal interface-only boot DB (built once for Upper, Not, and Pair).
DepInstalledBootIfaceDb:
	@set -euo pipefail; \
	libdir="$$('$(TEST_HC)' --print-libdir)"; \
	'$(RUNGHC)' installed_boot_db/clone_boot_iface_db.hs "$$libdir" '$(GHC_PKG)' boot_out; \
	db_flags="-clear-package-db -package-db ../boot_out/db"; \
	if_dir="../boot_out/interfaces"; \
	mkdir -p not_work; \
	cp OpenMapWorker.hs InstalledNotSource.hs InstalledNotProof.hs \
	   installed_boot_db/Override.hs installed_boot_db/Bridge.hs installed_boot_db/Call.hs installed_boot_db/Empty.hs not_work/; \
	( cd not_work && \
	  $(HC_BASE) -v0 -O0 -fomit-interface-pragmas -fno-write-if-simplified-core -c OpenMapWorker.hs && \
	  rm -f OpenMapWorker.hs OpenMapWorker.o && \
	  $(HC_BASE) $$db_flags -v0 -O0 -fomit-interface-pragmas -fno-write-if-simplified-core -c InstalledNotSource.hs && \
	  rm -f InstalledNotSource.hs InstalledNotSource.o && \
	  $(HC_BASE) $$db_flags -v0 -O0 -fomit-interface-pragmas -fno-write-if-simplified-core -c InstalledNotProof.hs && \
	  rflags="-fenable-rewrite-rules -fno-omit-interface-pragmas -fno-ignore-interface-pragmas -Wno-orphans -Wno-inline-rule-shadowing"; \
	  $(HC_BASE) $$db_flags -v0 -O0 $$rflags -c Override.hs Bridge.hs && \
	  rm -f Override.o Bridge.o && \
	  $(HC_BASE) $$db_flags -v0 -O1 $$rflags -ddump-rule-firings -c Call.hs > fired.log && \
	  grep -Fq 'Rule fired: not/override' fired.log && \
	  $(HC_BASE) $$db_flags -v0 -O0 $$rflags -c Empty.hs && \
	  sed -e 's/module InstalledNotProof/module Ruled/' -e 's/import InstalledNotSource/import Bridge/' InstalledNotProof.hs > Ruled.hs && \
	  ! $(HC_BASE) $$db_flags -v0 -O0 $$rflags -c Ruled.hs > rule.log 2>&1 && \
	  grep -Fq '[GHC-83605]' rule.log ); \
	mkdir -p pair_exp pair_cli pair_staged; \
	cp PreludePairExport.hs WrongRigidPair.hs pair_exp/; \
	( cd pair_exp && \
	  $(HC_BASE) $(ghcThWayFlags) $$db_flags -v0 -O0 -i -fno-omit-interface-pragmas -c PreludePairExport.hs && \
	  cp PreludePairExport.hi "$$if_dir/" && \
	  ! $(HC_BASE) $(ghcThWayFlags) $$db_flags -v0 -O0 -i "-i$$if_dir" -c WrongRigidPair.hs > rej.log 2>&1 && \
	  grep -Fq '[GHC-25897]' rej.log ); \
	cp NativeOpenInstalledPair.hs WrongGroundPair.hs WrongPairNamespace.hs pair_cli/; \
	( cd pair_cli && \
	  $(HC_BASE) $(ghcThWayFlags) $$db_flags -v0 -O0 -i "-i$$if_dir" -c NativeOpenInstalledPair.hs && \
	  ! $(HC_BASE) $(ghcThWayFlags) $$db_flags -v0 -O0 -i "-i$$if_dir" -c WrongGroundPair.hs > g.log 2>&1 && \
	  grep -Eq 'GHC-(83865|18872)' g.log && \
	  ! $(HC_BASE) $(ghcThWayFlags) $$db_flags -v0 -O0 -i "-i$$if_dir" -c WrongPairNamespace.hs > ns.log 2>&1 && \
	  grep -Fq '[GHC-37479]' ns.log && \
	  $(HC_BASE) $(ghcThWayFlags) -v0 -O0 NativeOpenInstalledPair.o ../pair_exp/PreludePairExport.o -o client && \
	  ./client > actual.out && \
	  diff -u ../NativeOpenInstalledPair.stdout actual.out ); \
	cp InstalledStagedPair.hs WrongPairRule.hs pair_staged/; \
	( cd pair_staged && \
	  ! $(HC_BASE) $(ghcThWayFlags) -v0 -O0 -fno-omit-interface-pragmas -fenable-rewrite-rules -c InstalledStagedPair.hs > staged.log 2>&1 && \
	  test "$$(grep -Fc '[GHC-83605]' staged.log)" = 2 && \
	  ! $(HC_BASE) $(ghcThWayFlags) -v0 -O0 -i -i. "-i$$if_dir" -fno-ignore-interface-pragmas -fenable-rewrite-rules -c WrongPairRule.hs > wr.log 2>&1 && \
	  grep -Fq '[GHC-83605]' wr.log )

# A hole-fit search in GHCi and in --make mode loads the type of an installed
# function that mentions the table of fst. GHC builds that table while it
# loads the interface, inside dontLeakTheHUG.
# See Note [Source tables of imported functions] in GHC.Tc.Gen.ImportedTable.
DepHoleFitsPackageDb:
	@set -euo pipefail; \
	libdir="$$('$(TEST_HC)' --print-libdir)"; \
	unit="tiny-0.1"; \
	base_id="$$('$(GHC_PKG)' --global-package-db "$$libdir/package.conf.d" --no-user-package-db field base id --simple-output | head -n1)"; \
	mkdir -p hf_lib hf_cli; \
	cp package_hole_fits/Lib.hs hf_lib/; \
	( cd hf_lib && $(HC_BASE) -v0 -O0 -hide-all-packages -package base -this-unit-id "$$unit" -dynamic-too -c Lib.hs ); \
	'$(GHC_PKG)' init hf_db; \
	printf 'name: tiny\nversion: 0.1\nid: %s\nkey: %s\nexposed: True\nexposed-modules: Lib\nimport-dirs: "%s/hf_lib"\ndepends: %s\n' \
	  "$$unit" "$$unit" "$$PWD" "$$base_id" | '$(GHC_PKG)' --global-package-db "$$libdir/package.conf.d" --no-user-package-db --package-db hf_db register - >/dev/null; \
	cp package_hole_fits/Client.hs hf_cli/; \
	( cd hf_cli && \
	  flags="-hide-all-packages -package base -package-db ../hf_db -package-id $$unit"; \
	  ! $(HC_BASE) -v0 $$flags --make -no-link Client.hs > make.log 2>&1 && \
	  grep -Fq 'GHC-88464' make.log && ! grep -Fq 'panic' make.log && \
	  printf ':load Client.hs\n:quit\n' | '$(TEST_HC)' $(TEST_HC_OPTS_INTERACTIVE) -package-env - $$flags > ghci.log 2>&1; \
	  grep -Fq 'GHC-88464' ghci.log && ! grep -Fq 'panic' ghci.log )

# Installed package facade DB hiding internal retained vector representations.
DepPackageFacadeDb:
	@set -euo pipefail; \
	libdir="$$('$(TEST_HC)' --print-libdir)"; \
	unit="retained-vector-facade-0.1"; \
	base_id="$$('$(GHC_PKG)' --global-package-db "$$libdir/package.conf.d" --no-user-package-db field base id --simple-output | head -n1)"; \
	exp_id="$$('$(GHC_PKG)' --global-package-db "$$libdir/package.conf.d" --no-user-package-db field ghc-experimental id --simple-output | head -n1)"; \
	ar_cmd="$$('$(TEST_HC)' --info | sed -n 's/^ ,("ar command","\(.*\)")$$/\1/p')"; \
	mkdir -p fac_prov fac_lib fac_cli; \
	cp PackedVecLibrary.hs RetainedCharVector.hs RetainedCharLength.hs RetainedCharProjection.hs package_facade_db/PublicVector.hs fac_prov/; \
	( cd fac_prov && \
	  $(HC_BASE) -v0 -O2 -i -i. -hide-all-packages -package base -package-id "$$exp_id" -fwrite-source-equations -this-unit-id "$$unit" --make -no-link PublicVector.hs && \
	  cp ./*.hi ../fac_lib/ && \
	  "$$ar_cmd" rcs "../fac_lib/libHS$$unit.a" ./*.o ); \
	'$(GHC_PKG)' init fac_db; \
	printf 'name: retained-vector-facade\nversion: 0.1\nid: %s\nkey: %s\nexposed: True\nexposed-modules: PublicVector\nhidden-modules: PackedVecLibrary RetainedCharVector RetainedCharLength RetainedCharProjection\nimport-dirs: "%s/fac_lib"\nlibrary-dirs: "%s/fac_lib"\nhs-libraries: HS%s\ndepends: %s %s\n' \
	  "$$unit" "$$unit" "$$PWD" "$$PWD" "$$unit" "$$base_id" "$$exp_id" | '$(GHC_PKG)' --global-package-db "$$libdir/package.conf.d" --no-user-package-db --package-db fac_db register - >/dev/null; \
	cp package_facade_db/FacadeMain.hs fac_cli/Main.hs; \
	cp package_facade_db/FacadeForward.hs package_facade_db/FacadeForge.hs package_facade_db/FacadeHidden.hs fac_cli/; \
	( cd fac_cli && \
	  cflags="-v0 -i -i. -hide-all-packages -package base -static -package-db ../fac_db -package-id $$unit"; \
	  for opt in -O0 -O2; do \
	    $(HC_BASE) $$cflags $$opt -fforce-recomp Main.hs -o observe || exit 1; \
	    test "$$(./observe)" = '(1,"r")' || exit 1; \
	    $(HC_BASE) $$cflags $$opt -fforce-recomp -c FacadeForward.hs || exit 1; \
	  done && \
	  ! $(HC_BASE) $$cflags -fforce-recomp -DWRONG -c FacadeForward.hs > wrong.log 2>&1 && \
	  grep -Fq 'GHC-83865' wrong.log && \
	  ! $(HC_BASE) $$cflags -fforce-recomp -c FacadeForge.hs > forge.log 2>&1 && \
	  grep -Fq 'GHC-01928' forge.log && \
	  ! $(HC_BASE) $$cflags -fforce-recomp -c FacadeHidden.hs > hidden.log 2>&1 && \
	  grep -Fq 'GHC-87110' hidden.log )
