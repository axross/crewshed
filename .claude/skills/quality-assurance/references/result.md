# Result delivery

A skipped producer can leave a script with a status but no report to read.

A changed invocation can fail before the script receives anything. Identify the effective shell, working directory, script path, arguments and expected exit status. Use available project script guidance for quoting, failure propagation and cleanup in inline or called scripts. Without it trace a representative value to the receiver and a failing operation through to the step result, including tolerated errors. Resolve remaining uncertainty with the actual interpreter.

## Trace a summary step

A writer needs the build result and one report path. With a skipped build it expects two arguments, `skipped` and `reports/build summary.txt`, and no artifact. A split path yields three arguments. A different working directory can prevent launch entirely. Failure to write should fail this job.

Normally compare observed argument counts and values with expectations after input changes. For tolerated failures or subsequent commands, normally compare exit status, step result and job result separately. A later success can hide the missing report.
