SHELL := /bin/bash
ROOT := $(CURDIR)
COYOTE ?= $(HOME)/coyote-apple/target/release/coyote-apple

.PHONY: all build gen data real rev_kernels prove prove_kernels prove_ane prove_systemic prove_verifier prove_negative prove_real prove_rev_clock clean

all: prove

build:
	cargo build --release --offline
	cd tools/ane_cell && cargo build --release --offline
	chmod +x tests/*.sh

gen: build
	./target/release/rev-genesis gen-data

data:
	mkdir -p data/raw
	curl -fsSL --retry 3 -o data/raw/horvath2013_coefficients.csv \
		"https://static-content.springer.com/esm/art%3A10.1186%2Fgb-2013-14-10-r115/MediaObjects/13059_2013_3156_MOESM3_ESM.csv"
	curl -fsSL --retry 3 -o data/raw/GSE54848-GPL13534_series_matrix.txt.gz \
		"https://ftp.ncbi.nlm.nih.gov/geo/series/GSE54nnn/GSE54848/matrix/GSE54848-GPL13534_series_matrix.txt.gz"
	echo "1d028d6ac2ca8fb4bc05f3a1453574f167b24e56414cc66512a854a5ac65f88c  data/raw/horvath2013_coefficients.csv" | shasum -a 256 -c -
	echo "355120134dbcb545a7c75e13e268efe4579374e0aafbdfb06e9c035a24bc29c3  data/raw/GSE54848-GPL13534_series_matrix.txt.gz" | shasum -a 256 -c -

real: build
	./target/release/rev-genesis real-clock

rev_kernels: build
	./target/release/rev-genesis gen-rev-kernels

prove_kernels: build
	COYOTE="$(COYOTE)" bash tests/prove_kernels.sh

prove_ane: gen
	COYOTE="$(COYOTE)" bash tests/prove_ane.sh

prove_systemic: build
	COYOTE="$(COYOTE)" bash tests/prove_systemic.sh

prove_verifier: prove_kernels prove_ane
	COYOTE="$(COYOTE)" bash tests/prove_verifier.sh

prove_negative: build
	COYOTE="$(COYOTE)" bash tests/prove_negative.sh

prove_real: build
	bash tests/prove_real.sh

prove_rev_clock: build
	COYOTE="$(COYOTE)" bash tests/prove_rev_clock.sh

prove: gen prove_kernels prove_ane prove_systemic prove_verifier prove_negative prove_real prove_rev_clock
	@echo "ALL REV-GENESIS PROOFS PASS"

clean:
	rm -rf artifacts
