/**
 * Is it really better, or was it luck? An AI does not do the same thing every time,
 * so a few tries more or less can be chance.
 */

/** ln(n!) */
const lnFact = (() => { const f = [0]; return (n) => { while (f.length <= n) f.push(f.at(-1) + Math.log(f.length)); return f[n]; }; })();
const choose = (n, k) => lnFact(n) - lnFact(k) - lnFact(n - k);

/**
 * How likely is a result this good if the fixes do nothing at all? For every task the tries before and
 * after are thought to be shuffled (an exact permutation test within tasks). No assumption about how
 * hard the tasks are is needed.
 * @param {{before: boolean[], after: boolean[]}[]} tasks
 * @returns {number} between 0 and 1. Below 0.05 one usually speaks of a real difference
 */
export function chance(tasks) {
  let dist = [1];
  let got = 0;
  for (const { before, after } of tasks) {
    const [n, m] = [before.length, after.length];
    const ok = [...before, ...after].filter(Boolean).length;
    got += after.filter(Boolean).length;
    const next = new Array(dist.length + m).fill(0);
    for (let k = Math.max(0, ok - n); k <= Math.min(m, ok); k++) {
      const p = Math.exp(choose(ok, k) + choose(n + m - ok, m - k) - choose(n + m, m));
      dist.forEach((d, i) => { next[i + k] += d * p; });
    }
    dist = next;
  }
  return Math.min(1, dist.slice(got).reduce((a, x) => a + x, 0));
}

/** The numbers of a list of visits. @param {{ok: boolean, steps: number, task: string, spent: {in: number, out: number, cost: number}}[]} visits */
export function numbers(visits) {
  const n = visits.length;
  const sum = (f) => visits.reduce((a, v) => a + f(v), 0);
  return { tries: n, ok: sum((v) => Number(v.ok)), rate: n ? sum((v) => Number(v.ok)) / n : 0, steps: sum((v) => v.steps), in: sum((v) => v.spent.in), out: sum((v) => v.spent.out), cost: sum((v) => v.spent.cost) };
}

/** Before and after side by side, for all tasks or some of them. */
export function compare(before, after) {
  const names = [...new Set([...before, ...after].map((v) => v.task))];
  const tasks = names.map((task) => ({ task, before: before.filter((v) => v.task === task).map((v) => v.ok), after: after.filter((v) => v.task === task).map((v) => v.ok) }));
  return { before: numbers(before), after: numbers(after), chance: chance(tasks), tasks };
}
