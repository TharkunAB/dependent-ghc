TOP=../../..
include $(TOP)/mk/boilerplate.mk
include $(TOP)/mk/test.mk

reflected_rhs_hc = '$(TEST_HC)' $(TEST_HC_OPTS) -v0 -dcore-lint -dstg-lint

.PHONY: ReflectedRhs
ReflectedRhs:
	mkdir -p writer reader
	$(reflected_rhs_hc) -outputdir writer -c ReflectedRhsProvider.hs
	cp writer/ReflectedRhsProvider.hi writer/ReflectedRhsProvider.o ReflectedRhs.hs reader/
	cd reader && $(reflected_rhs_hc) -c ReflectedRhs.hs
	$(reflected_rhs_hc) -o reader/check$(exeext) reader/ReflectedRhsProvider.o reader/ReflectedRhs.o
	reader/check$(exeext)
