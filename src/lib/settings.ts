/** Something the settings search can find: a section, or one row in it. */
export interface Entry { section: string; place: string; name: string; words: string; row: boolean }

/** Every word has to match. Names come before the extra words, and the start of a word before its middle. */
export function find(all: Entry[], q: string): Entry[] {
  const want = q.toLowerCase().split(/\s+/).filter(Boolean)
  if (!want.length) return []
  const rank = (e: Entry) => {
    let sum = 0
    for (const w of want) {
      const starts = (t: string) => ` ${t.toLowerCase()}`.includes(` ${w}`)
      const n = starts(e.name) ? 4 : e.name.toLowerCase().includes(w) ? 3 : starts(e.words) ? 2 : e.row && starts(e.place) ? 1 : 0
      if (!n) return 0
      sum += n
    }
    return sum
  }
  return all.map((e, i) => ({ e, i, n: rank(e) })).filter((x) => x.n).sort((a, b) => b.n - a.n || a.i - b.i).map((x) => x.e)
}
