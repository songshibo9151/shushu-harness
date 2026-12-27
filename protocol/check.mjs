// Offline interoperability check for the shipped, well-formed v1 fixtures.
// No dependencies, Rust process, network, authorization or real side effects.
// This is a canonical encoder for the supplied examples, not a JSON validator.
import { createHash } from 'node:crypto'
import { readFileSync } from 'node:fs'
import assert from 'node:assert/strict'

const read = relative => readFileSync(new URL(relative, import.meta.url), 'utf8')
const vectors = JSON.parse(read('vectors.json'))
const schema = JSON.parse(read('event.schema.json'))
const paths = new Set(['samples/journey.jsonl', 'samples/policy.jsonl', 'samples/amendments.jsonl'])
// Wire order is explicit. Never sort keys alphabetically or rely on incoming order.
const fields = new Map(Object.entries({
  open: 'goal criterion boundary',
  amend: 'task goal criterion boundary reason',
  pause: 'task revision checkpoint next',
  resume: 'task pause',
  submit: 'task revision artifact',
  inspect: 'task submission evidence goal_ok system_ok',
  accept: 'task inspection', cancel: 'task reason',
  grant: 'task acceptance effect until', revoke: 'task grant',
  reserve: 'task grant effect', settle: 'task reservation receipt delivered',
  propose: 'kind source tags until acceptance', review: 'memory approve',
  sleep: 'memory', wake: 'memory', retire: 'memory reason', forget: 'memory',
  correct: 'memory replacement', fit: 'labels', probe: 'trial labels',
  adopt: 'trial', revert: 'trial reason'
}))
const select = (source, order) => {
  const keys = order.split(' ')
  assert.deepEqual(Object.keys(source).sort(), [...keys].sort())
  return Object.fromEntries(keys.map(k => [k, source[k]]))
}
function encode(event) {
  const out = select(event, 'id at role action')
  const a = { ...out.action }
  assert(fields.has(a.type))
  if (a.type === 'propose') a.acceptance ??= null
  if (a.labels) a.labels = a.labels.map(label => select(label, 'sample hits useful'))
  out.action = select(a, 'type ' + fields.get(a.type))
  return JSON.stringify(out, (_, v) => {
    if (typeof v === 'number') assert(Number.isSafeInteger(v) && v >= 0)
    return v
  })
}
function reverseKeys(value) {
  if (Array.isArray(value)) return value.map(reverseKeys)
  if (value && typeof value === 'object')
    return Object.fromEntries(Object.entries(value).reverse().map(([k, v]) => [k, reverseKeys(v)]))
  return value
}
const seen = new Set()
let count = 0
assert.equal(vectors.protocol, 'shushu/v1')
assert.equal(vectors.initial, 'root')
for (const {path, heads} of vectors.streams) {
  assert(paths.delete(path))
  const data = read('../' + path)
  assert(data.endsWith('\n'))
  const rows = data.slice(0, -1).split('\n')
  assert.equal(rows.length, heads.length)
  let head = vectors.initial
  for (const [i, row] of rows.entries()) {
    const e = JSON.parse(row)
    seen.add(e.action.type)
    const canonical = encode(e)
    assert.equal(canonical, encode(reverseKeys(e)))
    head = createHash('sha256').update('shushu/v1\0').update(head).update('\0').update(canonical).digest('hex')
    assert.equal(head, heads[i], path + ' event ' + (i + 1))
    count++
  }
}
assert.equal(paths.size, 0)
assert.deepEqual(seen, new Set(fields.keys()))
const defined = schema.oneOf.flatMap(row => row.properties.action.oneOf.map(r => r.$ref.split('/').pop()))
assert.deepEqual(seen, new Set(defined))
console.log('Verified', count, 'checkpoint encodings across', seen.size, 'action types.')
