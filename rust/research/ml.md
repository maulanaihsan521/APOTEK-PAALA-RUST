# Research: ML (initial notes, 2026-12-17)
Sources: https://docs.rs/linfa , https://scikit-learn.org/stable/modules/ensemble.html
- sklearn estimators cannot be loaded in Rust (pickle format); retraining in Rust (linfa trees/RF or hand CART) will not be bit-identical (RNG, tie-breaks, split defaults).
- ADR-005 (user): serve stored prediction_runs/results/evaluations exactly; retrain wave deferred. Read endpoints must match byte-as-values.
- Feature pipeline (pandas lags/rolling/weather) is plain arithmetic over weekly series - port when retrain wave is decided; float tolerance then via --float-tolerance.
Fit: stored-reads full; retrain partial by nature.
