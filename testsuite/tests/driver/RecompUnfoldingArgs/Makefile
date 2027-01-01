TOP=../../..
include $(TOP)/mk/boilerplate.mk
include $(TOP)/mk/test.mk

BUILD = '$(TEST_HC)' $(TEST_HC_OPTS) --make -O -fhide-source-paths Main.hs

RecompUnfoldingArgs:
	cp Provider0.hs Provider.hs
	$(BUILD)
	./Main$(exeext)

	# Rename an argument in both the ordinary and INLINE unfoldings.
	sed 's/fresh/incoming/g' Provider0.hs > Provider.hs
	$(BUILD)
	./Main$(exeext)

	# Changing the ordinary unfolding must recompile Main.
	sed 's/fresh/incoming/g; s/(incoming, second, arg)/(second, incoming, arg)/' Provider0.hs > Provider.hs
	$(BUILD)
	./Main$(exeext)
