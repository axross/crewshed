# Lint and Format Gate

Check that the author met the project’s mandatory gates.

## Changes to the Gate Itself

A green build can reflect a disabled check. Treat any lint or format configuration, Git hook or CI workflow change as a risk to the gate itself.

Require evidence it still runs and fails on a violation. Flag Critical for any removal, narrowing or downgrade of a rule, checked path or gate step without stated justification. Normally ask which steps ran on the new configuration because even an empty run can exit zero.

## Format

Drift breaks CI. With a local checkout of the diff run the project formatter on changed files and flag any reformat as Critical. Otherwise inspect for inconsistent tabs and spaces, trailing whitespace, missing final newline and quote-style drift. Flag each as Critical.

Also flag hand formatting in otherwise untouched files because it exceeds the change's scope.

## Lint

Errors fail the build. Flag every introduced lint error as Critical. Watch for forbidden escape types such as `any`, undeclared package imports, platform or runtime imports or environment access outside allowed files, and other configured errors.

In modified files flag new warnings as Major. Normally report existing warnings as Minor with an invitation to clean them up while there. This distinguishes permitted cleanup from a regression.

## Suppressions

Unexplained exemptions can hide defects. Flag each new inline lint suppression without a same-line comment explaining why the rule is disabled there. Flag new block suppressions outside files the linter configuration exempts.

Normally flag new type-checker suppressions such as `ts-expect-error` without a comment explaining the upstream type bug.

## Type Safety Compliance

Bypasses can defer real failures to runtime. Flag any new escape cast or suppression swallowing a real error, applying project conventions where defined. Include `any`, unsafe double casts and type-error suppressions.

Flag missing explicit return types on new exported functions where required to keep the public contract visible. Where the project distinguishes type imports, normally flag ordinary imports of symbols used only as types to avoid implying runtime use.
