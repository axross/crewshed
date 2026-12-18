#!/usr/bin/env bash
# sourced by the relock scripts. annotations are GitHub Actions workflow commands,
# so anywhere else they print as plain lines. the output and summary helpers record
# through GitHub Actions file commands and fail loudly anywhere else, so a value
# cannot be dropped without notice. compatible with bash 3.2, and every helper
# returns 0 on success, so it is safe under set -e, set -u and pipefail.

# escapes a workflow-command message the way @actions/core does: percent, CR, LF.
_ci_escape_data() {
  local data=$1 percent='%' cr=$'\r' lf=$'\n'
  data=${data//"$percent"/%25}
  data=${data//"$cr"/%0D}
  data=${data//"$lf"/%0A}
  printf '%s' "$data"
}

# prints one annotation: a workflow command under GitHub Actions, a plain line elsewhere.
_ci_annotate() {
  local level=$1
  shift
  if [[ "${GITHUB_ACTIONS:-}" == true ]]; then
    printf '::%s::%s\n' "$level" "$(_ci_escape_data "$*")"
  else
    printf '%s: %s\n' "$level" "$*"
  fi
}

ci_error() {
  _ci_annotate error "$@"
}

ci_warning() {
  _ci_annotate warning "$@"
}

ci_notice() {
  _ci_annotate notice "$@"
}

# ci_set_output <name> <value>: appends name=value to the file that GITHUB_OUTPUT
# names, for the later steps. a failed write passes the shell's own redirection
# error through and returns non-zero.
ci_set_output() {
  local name=${1-} value=${2-}
  if [[ "${GITHUB_ACTIONS:-}" != true ]]; then
    ci_error "ci_set_output: cannot record '$name' outside GitHub Actions."
    return 1
  fi
  if [[ -z "$name" || "$name" == *=* || "$name" == *$'\n'* ]]; then
    ci_error "ci_set_output: the name must be non-empty and hold no '=' or newline."
    return 1
  fi
  if [[ "$value" == *$'\n'* ]]; then
    ci_error "ci_set_output: the value for '$name' contains a newline, which this helper does not encode."
    return 1
  fi
  if [[ -z "${GITHUB_OUTPUT:-}" ]]; then
    ci_error "ci_set_output: cannot record '$name' because GITHUB_OUTPUT is not set."
    return 1
  fi
  printf '%s=%s\n' "$name" "$value" >> "$GITHUB_OUTPUT" || return 1
}

# ci_summary: appends standard input to the step summary under GitHub Actions, and
# reads and discards it anywhere else.
ci_summary() {
  if [[ "${GITHUB_ACTIONS:-}" != true ]]; then
    cat > /dev/null
    return 0
  fi
  if [[ -z "${GITHUB_STEP_SUMMARY:-}" ]]; then
    cat > /dev/null
    ci_error "ci_summary: cannot record the summary because GITHUB_STEP_SUMMARY is not set."
    return 1
  fi
  cat >> "$GITHUB_STEP_SUMMARY" || return 1
}
