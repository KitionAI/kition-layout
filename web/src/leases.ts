/**
 * Leases around Layout's edits in live editing (Kit UI protocol 7b), for a host that coordinates
 * them (One's `page` lock class).
 *
 * - A command, a script and a dialog's preview take the leases the engine plans for them by a trial
 *   run (`collaborationScopes`, `bindings/wasm/src/live.rs`). When the plan cannot be made, the edit
 *   is refused with a notice, never run unleased (L4).
 * - A press of the selection tools takes the items it hits; a press of a frame, shape, line or pencil
 *   tool, or of the type tool on empty canvas, takes the order of the spread it lands on (L5): the
 *   new item joins that order. Arrow keys and Delete take the selected items.
 * - A dialog, a style's rename field and a guide drag hold their subject's leases while open.
 * - Before an edit that was leased earlier writes (a press's release, a dialog's OK or its preview
 *   kept, a lease another edit of this page still holds), every lease is reconfirmed
 *   (`kitLeases().reconfirm`): one that expired while the connection was down and is held by someone
 *   else now, or a host that cannot be reached, drops the edit and tells the person (L2).
 */
import { useEffect, useRef, useState } from 'react'
import {
  createKitStrings,
  kitLeases,
  withObjectLease,
  type HostConnection,
  type KitEngine,
  type KitPresence,
  type LeaseOptions,
  type LeaseOutcome,
} from '@kition/sdk/editor'
import { KitRpcError } from '@kition/sdk/protocol'
import { CATALOGS } from './strings'

export type Bounds = [number, number, number, number]
export type Row = {
  id: string
  kind: string
  parent: string
  local?: number
  index?: number
  name?: string
  group?: boolean
  bounds?: Bounds
  layer?: string
  page?: string
  spread?: string
  pageIndex?: number
  story?: number
  note?: number
  cell?: object
  frames?: string[]
}
export type Scene = { rows: Row[]; presence: KitPresence; tool: string; editingParents: boolean; activeLayer: number; composing: boolean }
type Scope = { type: 'page'; page: string } | { type: 'object'; page: string; id: string }
type Params = Record<string, unknown>
type Agent = Parameters<KitEngine['execute']>[3]
const order = (container: string): Scope => ({ type: 'page', page: 'order:' + container })
const object = (container: string, id: string): Scope => ({ type: 'object', page: container, id })
export const sceneOf = async (doc: KitEngine): Promise<Scene> => JSON.parse(await doc.invoke<string>('collaborationScene'))
export function parseScope(key: string): Scope | null {
  if (!key.startsWith('{')) return null
  try {
    const s = JSON.parse(key)
    if (typeof s.page === 'string' && (s.type === 'page' || (s.type === 'object' && typeof s.id === 'string'))) return s
  } catch {
    /* Custom host scopes can be opaque. */
  }
  return null
}

function itemScopes(scene: Scene, rows: Row[], structural = false): Scope[] {
  const scopes: Scope[] = []
  for (const row of rows) {
    // The order belongs to the immediate tree parent. A page/layer spanning several tree
    // branches is also a container. Publishing membership lets the host arbitrate both ways.
    let parent: string | undefined = row.parent
    const containers = new Set<string>()
    while (parent && !containers.has(parent)) {
      containers.add(parent)
      parent = scene.rows.find((r) => r.id === parent)?.parent
    }
    if (row.layer) containers.add(row.layer)
    if (row.page) containers.add(row.page)
    for (const id of containers) scopes.push(object(id, row.id))
    if (row.group || ['layer', 'spread', 'parent', 'page'].includes(row.kind)) {
      scopes.push({ type: 'page', page: row.id }, order(row.id))
    }
    if (structural) scopes.push(order(row.parent))
  }
  return scopes
}

const values = (v: unknown): unknown[] => (Array.isArray(v) ? v : v == null ? [] : [v])
/**
 * What a dialog, a rename field or a guide drag holds while it is open, before its command runs
 * (the command itself takes what its trial run plans): the definitions, pages, layers, guides or
 * items its parameters name, else the selected items.
 */
function subjectScopes(s: Scene, c: string, p: Params, agent?: Agent): Scope[] {
  const rows = s.rows
  const by = (kind: string) => rows.filter((r) => r.kind === kind)
  const saved = agent?.state.state ? JSON.parse(agent.state.state) : null
  const selected = agent?.set?.on ?? saved?.selection?.items ?? s.presence.selection
  const find = (kind: string, refs: unknown[]) =>
    by(kind).filter(
      (r) => refs.includes(r.id) || (r.local !== undefined && (refs.includes(r.local) || refs.includes(String(r.local)))) || refs.includes(r.name),
    )
  const named = [...values(p.ids), ...values(p.id), ...values(p.frame)]
  const items = find('item', named.length ? named : selected)
  const spreadKind = s.editingParents ? 'parent' : 'spread'
  const ref = p.spread
  const spread = rows.find((r) => {
    if (typeof ref === 'string') return r.id === ref || (r.kind === 'parent' && (r.name === ref || r.name?.split('-')[0] === ref))
    if (typeof ref === 'object' && ref && 'kind' in ref && 'index' in ref)
      return r.kind === (ref.kind === 'parent' ? 'parent' : 'spread') && r.index === ref.index
    return r.kind === 'spread' && r.index === (ref ?? 0)
  })
  if (c.startsWith('guide.')) {
    if (!spread || c === 'guide.add') return []
    return itemScopes(
      s,
      by('guide').filter((r) => r.spread === spread.id && r.pageIndex === Number(p.page ?? 0) && r.index === Number(p.index)),
    )
  }
  if (/^layout\.parents\./.test(c)) {
    if (c.endsWith('.edit')) return []
    const target = by('parent').filter(
      (r) => r.id === p.parent || r.local === p.parent || r.name === p.parent || r.name?.split('-')[0] === p.parent,
    )
    return [...(c.endsWith('.set') && p.pages == null ? [] : [order('layout')]), ...itemScopes(s, target)]
  }
  if (
    /^layout\.(pages\.|pageSize|marginsAndColumns|addAlternate|deleteAlternate|spreadShuffle|rotateSpreadView|documentSetup|section|addGuides)|^page\.|^guide\./.test(
      c,
    )
  ) {
    const refs =
      c === 'layout.pages.applyParent'
        ? values(p.pages).map((i) => Number(i) - 1)
        : c === 'layout.pages.toSpread'
          ? [Number(p.page) - 1]
          : p.pages != null
            ? values(p.pages)
            : values(p.from ?? p.page ?? 0)
    const targets = rows.filter((r) => r.kind === 'page' && refs.includes(r.index) && by(spreadKind).some((sp) => sp.id === r.parent))
    if (spread && (p.spread != null || /Spread|spreadShuffle/.test(c))) targets.push(spread)
    const structural = /\.(insert|delete|move|toSpread|duplicateSpread|addAlternate|deleteAlternate)$/.test(c) && c.startsWith('layout.')
    return [...(structural ? [order('layout')] : []), ...itemScopes(s, c === 'layout.pages.insert' ? [] : targets)]
  }
  if (c.startsWith('layer.')) {
    if (['layer.activate', 'layer.selectItems'].includes(c)) return []
    const structural = /\.(new|duplicate|delete|deleteUnused|merge|move)$/.test(c)
    const targets =
      c === 'layer.new'
        ? []
        : /\.(deleteUnused|others)$/.test(c)
          ? by('layer')
          : find('layer', [...values(p.ids ?? p.id ?? saved?.activeLayer ?? s.activeLayer), ...values(p.into)])
    return [...(structural ? [order('layout.layers')] : []), ...itemScopes(s, targets)]
  }
  if (/^(swatch\.|style\.(paragraph|character|object|table|cell)\.)/.test(c) && !c.endsWith('.apply')) {
    const kind = c.startsWith('swatch.') ? 'swatch' : c.split('.')[1]
    return itemScopes(s, find(kind, [...values(p.name), ...values(p.names), ...values(p.swatch), ...values(p.swatches)]))
  }
  if (c === 'file.place') return p.frame == null ? [] : itemScopes(s, items)
  if (/^frame\.(add|grid)$/.test(c)) return spread ? [order(spread.id)] : []
  if (/^frame\.(thread|unthread)$/.test(c))
    return itemScopes(s, find('item', [...values(p.from), ...values(p.to), ...values(p.frame), ...items.map((r) => r.id)]), true)
  if (
    /^(text\.(?!convertToOutlines|onPath|pathOptions)|select\.|tool\.|file\.|story\.|layout\.list|path\.add$|shape\.|edit\.(undo|redo|copy|selectAll|deselectAll|find|replace)$)/.test(
      c,
    )
  )
    return []
  if (!named.length && s.presence.caret && /^(edit\.(delete|cut|paste)|style\.(paragraph|character)\.apply)/.test(c)) return []
  if (c === 'object.showAll' || c === 'object.unlockAll') return itemScopes(s, by('item'))
  if (c === 'object.setLayer') {
    return [...itemScopes(s, items, true), ...items.flatMap((item) => find('layer', values(p.layer)).map((layer) => object(layer.id, item.id)))]
  }
  const structural = /^(arrange\.|object\.(arrange|setLayer|makeCompoundPath|releaseCompoundPath)|edit\.(delete|cut))/.test(c)
  return itemScopes(s, items, structural)
}

function intersects(key: string, s: Scope, scene?: Scene) {
  if (key === '*') return true
  const other = parseScope(key)
  if (!other) return false
  if (other.type === 'object' && s.type === 'object') return other.id === s.id
  if (other.page === s.page) return true
  if (!scene) return false
  const member = s.type === 'object' ? s : other.type === 'object' ? other : null
  if (!member) return false
  const container = s.type === 'page' ? s.page : other.page
  let row = scene.rows.find((r) => r.id === member.id)
  while (row) {
    if ([row.parent, row.layer, row.page].includes(container)) return true
    row = scene.rows.find((r) => r.id === row?.parent)
  }
  return false
}

function latch() {
  let resolve!: () => void
  const promise = new Promise<void>((r) => {
    resolve = r
  })
  return { promise, resolve }
}
type Refusal = Extract<LeaseOutcome, { granted: false }>
type Held = { release: () => void; finished: Promise<void>; ready: Promise<void>; users: number }
/** Gives back what an edit took; `confirm` first asks whether this session still holds it all (L2). */
export type Release = (() => Promise<void>) & { confirm: () => Promise<Refusal | null> }

/** The person's words for a refusal: who holds it, or that the other editors cannot be reached. */
function refusalTitle(host: HostConnection, refusal: Refusal) {
  const t = createKitStrings(CATALOGS, host.init.locale)
  if (refusal.reason === 'unavailable') return t('leaseUnreachable')
  if (refusal.reason === 'read-only') return t('leaseReadOnly')
  return refusal.holder ? t('leaseHeld', { name: refusal.holder.name }) : t('leaseHeldSomeone')
}

/** The error an edit refused for `refusal` rejects with (the host told the person already). */
function refused(host: HostConnection, refusal: Refusal) {
  return new KitRpcError(-32000, refusalTitle(host, refusal), { reason: refusal.reason, holder: refusal.holder })
}

/** Tells the person why an edit leased earlier was not written (`withObjectLease` tells a first refusal). */
function tellRefusal(host: HostConnection, refusal: Refusal) {
  const title = refusalTitle(host, refusal)
  const color = refusal.holder?.color
  host.notify(refusal.reason === 'held' ? { level: 'info', title, ...(color ? { color } : {}) } : { level: 'warning', title })
}

// withObjectLease owns the whole callback. A gesture and a panel sharing a local grant
// keep it alive until the last operation ends. On partial acquisition, release in reverse.
function reservations(host: HostConnection, doc: KitEngine) {
  const held = new Map<string, Held>()
  const leases = kitLeases(host)
  let closed = false
  async function take(s: Scope, scene?: Scene, options?: LeaseOptions): Promise<() => Promise<void>> {
    const key = JSON.stringify(s)
    let grant = held.get(key)
    if (grant) {
      // Another edit of this page holds it: it may have expired meanwhile (L2).
      const outcome = await leases.reconfirm(key)
      if (!outcome.granted) {
        tellRefusal(host, outcome)
        throw refused(host, outcome)
      }
    } else {
      const entered = latch(),
        done = latch()
      const conflict = leases.list().find((l) => !l.holder.self && intersects(l.scope, s, scene))
      const finished = withObjectLease(
        host,
        conflict?.scope ?? key,
        async () => {
          entered.resolve()
          await done.promise
        },
        options,
      ).then((outcome) => {
        if (!outcome.granted) throw refused(host, outcome)
      })
      grant = { ready: Promise.race([entered.promise, finished]), finished, release: done.resolve, users: 0 }
      held.set(key, grant)
    }
    grant.users++
    const current = grant
    try {
      await current.ready
    } catch (error) {
      held.delete(key)
      throw error
    }
    return async () => {
      if (--current.users === 0) {
        held.delete(key)
        current.release()
        await current.finished
      }
    }
  }
  async function acquire(scopes: Scope[], options?: LeaseOptions): Promise<Release> {
    const releases: (() => Promise<void>)[] = []
    const keys = [...new Set(scopes.map((s) => JSON.stringify(s)))]
    const release = Object.assign(
      async () => {
        for (const drop of releases.splice(0).reverse()) await drop()
      },
      {
        confirm: async () => {
          // Someone else holding one of them refuses it before anything is asked again.
          for (const key of keys) {
            const other = leases.heldByOther(key)
            if (other) return { granted: false as const, reason: 'held' as const, holder: other.holder }
          }
          for (const key of keys) {
            const outcome = await leases.reconfirm(key)
            if (!outcome.granted) return outcome
          }
          return null
        },
      },
    )
    try {
      const scene = keys.length && leases.list().some((l) => !l.holder.self) ? await sceneOf(doc) : undefined
      for (const key of keys) {
        if (closed) throw new Error('Document closed')
        releases.push(await take(JSON.parse(key), scene, options))
      }
      if (closed) throw new Error('Document closed')
      return release
    } catch (error) {
      await release()
      throw error
    }
  }
  return {
    acquire,
    close: () => {
      closed = true
      for (const g of held.values()) g.release()
    },
  }
}

const nothing: Release = Object.assign(async () => {}, { confirm: async () => null })
const editors = new WeakMap<KitEngine, (command: string, params: Params) => Promise<Release>>()

/** A canvas gesture may finish or be cancelled while its host requests are in flight. */
export function beginLayoutEdit(doc: KitEngine | null, command: string, params: Params): Promise<Release> {
  return (doc && editors.get(doc)?.(command, params)) || Promise.resolve(nothing)
}

/** A property edit holds the same grants as its previews and final command until the field closes. */
export function useEditLease(doc: KitEngine | null, command: string, params: Params | undefined, refused: () => void) {
  const acquiring = doc && params !== undefined && editors.has(doc)
  const key = acquiring ? JSON.stringify([command, params]) : ''
  const [granted, setGranted] = useState('')
  const close = useRef(refused)
  close.current = refused
  useEffect(() => {
    if (!key || !doc) return
    let active = true
    let release: Release | undefined
    const [name, subject] = JSON.parse(key)
    void editors
      .get(doc)?.(name, subject)
      .then(
        async (drop) => {
          if (!active) {
            await drop()
            return
          }
          release = drop
          setGranted(key)
        },
        () => {
          if (active) close.current()
        },
      )
    return () => {
      active = false
      setGranted('')
      void release?.()
    }
  }, [doc, key])
  return !key || key === granted
}

/** Tools whose press makes a new item on the spread it lands on (L5). */
const MAKERS = /^(rectangleFrame|ellipseFrame|polygonFrame|rectangle|ellipse|polygon|line|pencil)$/

export function useLayoutLeases(doc: KitEngine | null, host: HostConnection) {
  useEffect(() => {
    if (!doc || !host.init.capabilities.includes('live-editing')) return
    const liveUpdate = doc.liveUpdate.bind(doc)
    doc.liveUpdate = async (request) => {
      const wasEditing = (doc.info.inspected.selection as { text?: unknown } | undefined)?.text
      const damage = await liveUpdate(request)
      if (request.method === 'liveReceive' && wasEditing && !(doc.info.inspected.selection as { text?: unknown } | undefined)?.text) {
        host.notify({ level: 'info', title: createKitStrings(CATALOGS, host.init.locale)('frameRemoved') })
      }
      return damage
    }
    return () => {
      doc.liveUpdate = liveUpdate
    }
  }, [doc, host])
  useEffect(() => {
    if (!doc || !host.init.capabilities.includes('lease') || host.readOnly) return
    const pool = reservations(host, doc)
    const t = createKitStrings(CATALOGS, host.init.locale)
    const readCommands = doc
      .commands()
      .then((commands) => new Set(commands.filter((command) => command.mutates === false).map((command) => command.id)))
    const execute = doc.execute.bind(doc),
      tool = doc.tool.bind(doc),
      invoke = doc.invoke.bind(doc)
    /** What the engine's trial run plans (L4: an error when it cannot plan, never an unleased edit). */
    async function plan(request: Params, agent?: Agent): Promise<Scope[]> {
      const state = agent?.state.state
      const on = agent?.set?.on
      let scopes: string[]
      try {
        scopes = JSON.parse(
          await invoke<string>('collaborationScopes', JSON.stringify({ ...request, ...(state ? { state } : {}), ...(on?.length ? { on } : {}) })),
        )
      } catch (error) {
        const title = t('leasePlanFailed')
        host.notify({ level: 'warning', title })
        throw new KitRpcError(-32000, title, { reason: 'plan', cause: String(error) })
      }
      return scopes.map((scope) => JSON.parse(scope) as Scope)
    }
    editors.set(doc, async (c, p) => {
      const scopes = [...(await plan({ command: c, params: p })), ...subjectScopes(await sceneOf(doc), c, p)]
      return pool.acquire(scopes)
    })
    let gesture: Release | undefined,
      preview: Release | undefined,
      refusedPress = false
    doc.execute = async (c, p = {}, origin, agent) => {
      if ((await readCommands).has(c)) return execute(c, p, origin, agent)
      // A comment thread is taken with the comment permission, which a person who may only comment has.
      const drop = await pool.acquire(await plan({ command: c, params: p }, agent), c.startsWith('comment.') ? { permission: 'comment' } : undefined)
      try {
        return await execute(c, p, origin, agent)
      } finally {
        await drop()
      }
    }
    doc.invoke = async <T>(name: string, ...args: unknown[]) => {
      if (['runSteps', 'previewSteps', 'previewCommand'].includes(name)) {
        const steps: [string, Params][] = name === 'previewCommand' ? [[String(args[0]), JSON.parse(String(args[1]))]] : JSON.parse(String(args[1]))
        const drop = await pool.acquire(await plan({ steps }))
        try {
          const result = await invoke<T>(name, ...args)
          if (name !== 'runSteps') {
            await preview?.()
            preview = drop
          }
          return result
        } finally {
          if (drop !== preview) await drop()
        }
      }
      if (name === 'commitPreview' && preview) {
        // The preview's leases were taken when it was shown; keeping it writes (L2).
        const lost = await preview.confirm()
        if (lost) {
          tellRefusal(host, lost)
          await invoke('cancelPreview')
          await preview()
          preview = undefined
          throw refused(host, lost)
        }
      }
      try {
        return await invoke<T>(name, ...args)
      } finally {
        if (name === 'cancelPreview' || name === 'commitPreview') {
          await preview?.()
          preview = undefined
        }
      }
    }
    doc.tool = (async (name, args = [], settled = false, quiet = false) => {
      const event = name === 'pointer' ? JSON.parse(String(args[0])) : null
      const cancel = name === 'toolKey' && args[0] === 'Escape'
      if (event?.action === 'down') {
        await gesture?.()
        gesture = undefined
        refusedPress = false
        const scene = await sceneOf(doc)
        const hit = (row: Row) =>
          row.bounds && row.bounds[0] - 4 <= event.x && row.bounds[2] + 4 >= event.x && row.bounds[1] - 4 <= event.y && row.bounds[3] + 4 >= event.y
        const hitId = await invoke<string | undefined>('collaborationHit', event.x, event.y, event.zoom)
        const picked = scene.rows.find((r) => r.id === hitId)
        const selected = scene.rows.filter((r) => scene.presence.selection.includes(r.id))
        let targets: Scope[] = []
        if (MAKERS.test(scene.tool) || (['type', 'verticalType'].includes(scene.tool) && !picked)) {
          const spread = scene.rows.find((r) => ['spread', 'parent'].includes(r.kind) && hit(r))
          if (spread) targets = [order(spread.id)]
        } else if (!['type', 'verticalType', 'hand', 'zoom'].includes(scene.tool)) {
          targets = itemScopes(scene, picked && !selected.includes(picked) ? (event.mods?.shift ? [...selected, picked] : [picked]) : selected)
        }
        try {
          gesture = await pool.acquire(targets)
        } catch (error) {
          refusedPress = true
          throw error
        }
      }
      const end = event?.action === 'up' || cancel || name === 'selectTool'
      try {
        if (refusedPress && (event || cancel)) return await tool('toolState', [0, 0, '{}', event?.zoom ?? 1], true)
        if (event?.action === 'up' && gesture) {
          // The release writes: what the press took must still be this session's (L2).
          const lost = await gesture.confirm()
          if (lost) {
            tellRefusal(host, lost)
            // The engine drops the gesture and its preview; the release never reaches it.
            await invoke('cancelGesture')
            return await tool('toolState', [event.x, event.y, '{}', event.zoom ?? 1], true)
          }
        }
        if (!gesture && name === 'toolKey' && /^(Arrow|Delete$|Backspace$)/.test(String(args[0]))) {
          const scene = await sceneOf(doc)
          if (!scene.presence.caret) {
            const drop = await pool.acquire(
              itemScopes(
                scene,
                scene.rows.filter((r) => scene.presence.selection.includes(r.id)),
                ['Delete', 'Backspace'].includes(String(args[0])),
              ),
            )
            try {
              return await tool(name, args, settled, quiet)
            } finally {
              await drop()
            }
          }
        }
        return await tool(name, args, settled, quiet)
      } finally {
        if (end) {
          refusedPress = false
          await gesture?.()
          gesture = undefined
        }
      }
    }) as KitEngine['tool']
    return () => {
      editors.delete(doc)
      pool.close()
      doc.tool = tool
      doc.invoke = invoke
      doc.execute = execute
    }
  }, [doc, host])
}
