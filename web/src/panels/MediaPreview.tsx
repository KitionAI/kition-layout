import { useEffect, useRef, useState } from 'react'
import { IconButton, useKitEditor } from '@kition/sdk/editor'
import { PauseIcon, PlayIcon, XIcon } from '@kition/tessera/icons/react'

type Clip = { width: number; height: number; duration: number; audio: boolean; url?: string }

/** The engine supplies RGBA and decoded PCM. Use the sound output's clock when available. */
export function MediaPreview({ asset, name, close }: { asset: number; name: string; close: () => void }) {
  const { session, t } = useKitEditor()
  const doc = session.doc
  const [clip, setClip] = useState<Clip>()
  const [failure, setFailure] = useState('')
  const [playing, setPlaying] = useState(false)
  const [position, setPosition] = useState(0)
  const sound = useRef<HTMLAudioElement>(null)
  const canvas = useRef<HTMLCanvasElement>(null)
  const time = useRef(0)
  useEffect(() => {
    if (!doc) return
    let gone = false
    let url: string | undefined
    const open = async () => {
      const info = JSON.parse(await doc.invoke<string>('mediaOpen', asset)) as Clip
      if (gone) return
      if (info.audio) {
        const wav = await doc.invoke<Uint8Array>('mediaAudio', asset)
        if (gone) return
        url = URL.createObjectURL(new Blob([new Uint8Array(wav)], { type: 'audio/wav' }))
      }
      setClip({ ...info, url })
    }
    void open().catch((error) => { if (!gone) setFailure(String(error)) })
    return () => {
      gone = true
      if (url) URL.revokeObjectURL(url)
      void doc.invoke('mediaClose', asset).catch(() => undefined)
    }
  }, [doc, asset])

  // One picture in flight, even when the decoder is slower than the display.
  useEffect(() => {
    if (!doc || !clip || failure) return
    let gone = false
    let request = 0
    let last = performance.now()
    const draw = async () => {
      const now = performance.now()
      if (playing) time.current = sound.current?.currentTime ?? Math.min(clip.duration, time.current + (now - last) / 1000)
      last = now
      const at = time.current
      if (clip.width) {
        const bytes = await doc.invoke<Uint8Array>('mediaFrame', asset, at)
        if (gone) return
        canvas.current?.getContext('2d')?.putImageData(new ImageData(new Uint8ClampedArray(bytes), clip.width, clip.height), 0, 0)
      }
      if (playing) {
        setPosition(at)
        if (at >= clip.duration || sound.current?.ended) setPlaying(false)
        else request = requestAnimationFrame(tick)
      }
    }
    const tick = () => void draw().catch((error) => {
      if (!gone) { sound.current?.pause(); setFailure(String(error)) }
    })
    tick()
    return () => { gone = true; cancelAnimationFrame(request) }
  }, [doc, clip, asset, playing, playing ? null : position, failure])

  const seek = (value: number) => {
    if (sound.current) sound.current.currentTime = value
    time.current = value
    setPosition(value)
  }
  const toggle = () => {
    if (!clip) return
    if (playing) sound.current?.pause()
    else {
      if (time.current >= clip.duration || sound.current?.ended) seek(0)
      void sound.current?.play().catch((error) => { setFailure(String(error)); setPlaying(false) })
    }
    setPlaying(!playing)
  }
  return (
    <section aria-label={name} data-testid="layout-media-preview">
      <div className="layout-row">
        <span className="layout-row-text">{name}</span>
        <IconButton icon={XIcon} label={t('closePreview')} onClick={close} />
      </div>
      {failure ? <p role="alert">{failure}</p> : clip ? <>
        {clip.width > 0 && <canvas ref={canvas} width={clip.width} height={clip.height} style={{ width: '100%', maxHeight: 220, objectFit: 'contain' }} />}
        {clip.url && <audio ref={sound} src={clip.url} preload="auto" />}
        <div className="layout-row">
          <IconButton icon={playing ? PauseIcon : PlayIcon} label={t(playing ? 'mediaPause' : 'mediaPlay')} onClick={toggle} />
          <input type="range" aria-label={t('mediaPosition')} style={{ minWidth: 0, flex: 1 }} min={0} max={clip.duration} step={0.01} value={position} onChange={e => seek(e.currentTarget.valueAsNumber)} />
          <span>{position.toFixed(1)} / {clip.duration.toFixed(1)} s</span>
        </div>
      </> : <progress />}
    </section>
  )
}
