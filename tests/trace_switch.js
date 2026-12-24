// Print one routine trace through an extension's trace module.
// Usage: gjs -m tests/trace_switch.js TRACE_MODULE_PATH
const {print: trace} = await import(`file://${ARGV[0]}`);
trace('routine', 'trace');
