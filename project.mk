.PHONY: real accuracy

test: $(if $(and $(CI),$(filter Linux,$(shell uname))),real)

real:
	tests/real/run.sh $(IMAGE)

accuracy:
	tests/accuracy.sh
