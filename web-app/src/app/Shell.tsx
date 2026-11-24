/* eslint-disable react-refresh/only-export-components */
import { Suspense, useEffect, type ReactNode } from 'react'
import { AlertBanner } from './AlertBanner'
import { useHome } from './HomeContext'
import { modemMode } from '../format'
import { IGauge, IGlobe, IHome, IRoute, ISim, ISignal, IMoon, ISun } from '../icons'
import { Mark } from '../ui/Mark'
import { Spinner } from '../ui/primitives'
import { t } from '../i18n'

export type Group = 'home' | 'signal' | 'network' | 'modem' | 'proxy' | 'system'

export const NAV: { id: Group; label: string; icon: (p: { size?: number; className?: string }) => ReactNode }[] = [
  { id: 'home', label: t('Home'), icon: (p) => <IHome {...p} /> },
  { id: 'signal', label: t('Signal'), icon: (p) => <ISignal {...p} /> },
  { id: 'network', label: t('Network'), icon: (p) => <IGlobe {...p} /> },
  { id: 'modem', label: t('Modem'), icon: (p) => <ISim {...p} /> },
  { id: 'proxy', label: t('Proxy'), icon: (p) => <IRoute {...p} /> },
  { id: 'system', label: t('System'), icon: (p) => <IGauge {...p} /> },
]

const GROUP_TITLES: Record<Group, string> = {
  home: t('Home'),
  signal: t('Signal'),
  network: t('Network'),
  modem: t('Modem'),
  proxy: t('Proxy'),
  system: t('System'),
}

// ── Status pills (phone top bar) ─────────────────────────────────────────────

/** Connection pill and reading-age pill, from the shared dashboard heartbeat. */
function StatusPills() {
  const { data, status } = useHome()
  const mode = modemMode(data?.signal?.type)
  const ageMs = data?.sources?.signal?.age_ms
  let dot = 'bg-ink3'
  let text = t('Loading')
  if (status === 'error') {
    dot = 'bg-danger'
    text = t('Offline')
  } else if (data) {
    dot = data.wan?.connected ? (status === 'stale' ? 'bg-warn' : 'bg-ok') : 'bg-warn'
    text = data.wan?.connected ? t('Connected') : t('Disconnected')
  }
  return (
    <>
      <span className="inline-flex h-8 min-w-0 items-center gap-2 rounded-chip bg-surface px-3 text-meta font-semibold text-ink">
        <span className={`h-2 w-2 shrink-0 rounded-full ${dot}`} aria-hidden="true" />
        <span className="truncate">{text}</span>
        {data?.wan?.connected && mode !== '\u2014' && <span className="tnum shrink-0 text-ink3">{mode}</span>}
      </span>
      {ageMs != null && (
        <span className="tnum inline-flex h-8 shrink-0 items-center rounded-chip bg-surface px-3 text-meta font-medium text-ink2">
          {ageMs < 60_000 ? t('{n}s ago', { n: Math.floor(ageMs / 1000) }) : t('{n}m ago', { n: Math.floor(ageMs / 60_000) })}
        </span>
      )}
    </>
  )
}

// ── Shell ─────────────────────────────────────────────────────────────────────

export default function Shell({
  group,
  onNavigate,
  theme,
  onToggleTheme,
  children,
}: {
  group: Group
  onNavigate: (g: Group) => void
  theme: 'light' | 'dark'
  onToggleTheme: () => void
  children: ReactNode
}) {
  // Lock body scroll while nothing needs it; keeps mobile address bar behavior sane.
  useEffect(() => {
    document.body.style.overflow = ''
  }, [])

  const themeIcon =
    theme === 'dark' ? <ISun size={17} /> : <IMoon size={17} />

  return (
    <div className="flex h-full bg-bg">
      {/* Desktop sidebar */}
      <aside className="hidden w-60 shrink-0 flex-col bg-surface lg:flex">
        <div className="flex items-center gap-2.5 px-5 pb-6 pt-6">
          <Mark size={24} className="shrink-0 text-ink" />
          <div className="min-w-0">
            <p className="truncate text-[17px] font-bold tracking-[-0.01em] text-ink">U60 Pro</p>
            <p className="tnum truncate text-meta text-ink3">{window.location.hostname}</p>
          </div>
        </div>

        <nav aria-label={t('Main')} className="flex-1 space-y-1 px-3">
          {NAV.map((item) => (
            <button
              key={item.id}
              onClick={() => onNavigate(item.id)}
              className={`flex w-full items-center gap-3 whitespace-nowrap rounded-ctl px-3 py-2.5 text-sm font-semibold transition-colors coarse:min-h-11 ${
                group === item.id
                  ? 'bg-surface2 text-ink [&>svg]:text-accent'
                  : 'text-ink2 hover:bg-surface2/60 hover:text-ink'
              }`}
              aria-current={group === item.id ? 'page' : undefined}
            >
              {item.icon({ size: 19 })}
              {item.label}
            </button>
          ))}
        </nav>

        <div className="flex flex-wrap items-center gap-2 px-4 pb-3">
          <StatusPills />
        </div>
        <div className="px-5 pb-5 pt-1">
          <button
            onClick={onToggleTheme}
            className="flex items-center gap-2 text-meta font-medium text-ink2 transition-colors hover:text-ink coarse:min-h-11"
          >
            {themeIcon}
            {theme === 'dark' ? t('Light mode') : t('Dark mode')}
          </button>
        </div>
      </aside>

      {/* Main column */}
      <div className="flex min-w-0 flex-1 flex-col">
        {/* Phone status row: connection and reading age; the title follows in the page. */}
        <header
          className="flex min-h-14 shrink-0 items-center justify-between gap-2 bg-bg px-4 lg:hidden"
          style={{ paddingTop: 'env(safe-area-inset-top)' }}
        >
          <div className="flex min-w-0 items-center gap-2">
            <StatusPills />
          </div>
          <button
            onClick={onToggleTheme}
            className="flex h-8 w-8 shrink-0 items-center justify-center rounded-full bg-surface text-ink2 transition-colors hover:text-ink coarse:h-11 coarse:w-11"
            aria-label={t('Toggle theme')}
          >
            {themeIcon}
          </button>
        </header>

        <main tabIndex={-1} className="min-h-0 flex-1 overflow-y-auto">
          <div className="mx-auto w-full max-w-shell px-4 pb-32 pt-1 lg:px-8 lg:pb-10 lg:pt-8">
            <h1 className="mb-3 text-[30px] font-bold leading-tight tracking-[-0.02em] text-ink lg:hidden">
              {GROUP_TITLES[group]}
            </h1>
            <AlertBanner />
            <Suspense
              fallback={
                <div className="flex justify-center py-20 text-ink3">
                  <Spinner size={22} />
                </div>
              }
            >
              {children}
            </Suspense>
          </div>
        </main>

        {/* Phone tab bar: a floating capsule above the home indicator. */}
        <nav
          aria-label={t('Main')}
          className="fixed inset-x-3 z-30 rounded-[28px] border border-line/10 bg-surface/85 p-1.5 shadow-xl backdrop-blur-xl lg:hidden"
          style={{ bottom: 'calc(0.75rem + env(safe-area-inset-bottom))' }}
        >
          <div className="mx-auto flex max-w-md items-stretch justify-between gap-0.5">
            {NAV.map((item) => {
              const active = group === item.id
              return (
                <button
                  key={item.id}
                  onClick={() => onNavigate(item.id)}
                  className={`focus-inset flex min-h-11 min-w-11 flex-1 flex-col items-center justify-center gap-0.5 rounded-[22px] py-1.5 text-caption font-semibold transition-colors ${
                    active ? 'bg-surface2 text-accent' : 'text-ink2 hover:text-ink'
                  }`}
                  aria-current={active ? 'page' : undefined}
                >
                  {item.icon({ size: 21 })}
                  {item.label}
                </button>
              )
            })}
          </div>
        </nav>
      </div>
    </div>
  )
}
