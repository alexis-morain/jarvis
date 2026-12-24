// The order of the issues timeline: blockers first, the user's own places kept, loops survived.
const assert = require("assert");
require("../public/code-timeline.js");
const { blockersOf, arrange, moved, positions } = globalThis.CodeTimelineLayout;

const issue = (number, blockedBy = []) => ({ number, blockedBy, milestone: "" });
const issues = [issue(1), issue(2, [1]), issue(3, [2]), issue(4)];
assert.deepStrictEqual(arrange(issues, {}, []), [[1, 4], [2], [3]]);
// a link added here counts like GitHub's, and a closed blocker does not
assert.deepStrictEqual(arrange(issues, {}, [[4, 1], [99, 4]]), [[4], [1], [2], [3]]);
assert.deepStrictEqual([...blockersOf(issues, [[99, 4]]).get(4)], []);
// a loop ends
assert.strictEqual(arrange([issue(1, [2]), issue(2, [1])], {}, []).flat().length, 2);
const next = moved([[1, 4], [2], [3]], 3, 0, 1);
assert.deepStrictEqual(next, [[1, 3, 4], [2]]);
assert.deepStrictEqual(arrange(issues, positions(next), []), next);
console.log("code-timeline : ok");
