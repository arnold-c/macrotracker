run_prod:
	./target/release/tracker-server --with-pass-cli

build_run_prod:
	cargo build-prod
	just run_prod
