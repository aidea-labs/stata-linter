# crates.io release

After the first manual publication of each crate, register the same GitHub
Trusted Publisher for all four packages (`stata-syntax`, `stata-lint`,
`stata-fmt`, and `stata-lint-cli`):

- Owner: `aidea-labs`
- Repository: `stata-linter`
- Workflow filename: `publish.yml`
- Environment: leave empty

No repository token, variable, or environment is required. Only Release Please
releases created on main trigger publication; its CLI draft still goes through
the existing Cargo Dist workflow separately. The publishing job verifies the
released commit and tags, skips versions already published, obtains a short-lived
OIDC token, then lets Cargo publish the selected workspace packages in dependency
order.

If a publication fails, use **Re-run failed jobs** on the original GitHub Actions
run after resolving the cause. Already-published versions will be skipped. Do
not create a new release or change a version merely to retry the upload.
