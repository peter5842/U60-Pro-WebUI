import plugin from 'tailwindcss/plugin'

/** @type {import('tailwindcss').Config} */
export default {
  darkMode: ['class', '[data-theme="dark"]'],
  content: ['./index.html', './src/**/*.{js,ts,jsx,tsx}'],
  theme: {
    extend: {
      colors: {
        bg: 'rgb(var(--bg) / <alpha-value>)',
        surface: 'rgb(var(--surface) / <alpha-value>)',
        surface2: 'rgb(var(--surface-2) / <alpha-value>)',
        line: 'rgb(var(--line) / <alpha-value>)',
        ink: 'rgb(var(--text) / <alpha-value>)',
        ink2: 'rgb(var(--text-2) / <alpha-value>)',
        ink3: 'rgb(var(--text-3) / <alpha-value>)',
        accent: 'rgb(var(--accent) / <alpha-value>)',
        accentfill: 'rgb(var(--accent-fill) / <alpha-value>)',
        dangerfill: 'rgb(var(--danger-fill) / <alpha-value>)',
        ok: 'rgb(var(--ok) / <alpha-value>)',
        warn: 'rgb(var(--warn) / <alpha-value>)',
        danger: 'rgb(var(--danger) / <alpha-value>)',
        nr: 'rgb(var(--nr) / <alpha-value>)',
        onaccent: 'rgb(var(--on-accent) / <alpha-value>)',
        scrim: 'rgb(var(--scrim) / <alpha-value>)',
      },
      // One system face (design.md § Typography). `display` and `mono` resolve to it too: `mono`
      // is the readout voice (tabular figures, see index.css); `code` is the only true monospace.
      fontFamily: {
        sans: ['system-ui', '-apple-system', 'BlinkMacSystemFont', "'Segoe UI'", 'Roboto', "'PingFang SC'", "'Microsoft YaHei'", 'sans-serif'],
        display: ['system-ui', '-apple-system', 'BlinkMacSystemFont', "'Segoe UI'", 'Roboto', "'PingFang SC'", "'Microsoft YaHei'", 'sans-serif'],
        mono: ['system-ui', '-apple-system', 'BlinkMacSystemFont', "'Segoe UI'", 'Roboto', "'PingFang SC'", "'Microsoft YaHei'", 'sans-serif'],
        code: ['ui-monospace', 'SFMono-Regular', 'Menlo', 'Consolas', 'monospace'],
      },
      // Tailwind 3 only generates opacity modifiers on this scale; the default
      // scale lacks these steps, so e.g. `border-line/8` silently emitted nothing.
      opacity: {
        4: '0.04',
        6: '0.06',
        8: '0.08',
        12: '0.12',
      },
      fontSize: {
        caption: ['0.6875rem', { lineHeight: '1rem' }],
        meta: ['0.75rem', { lineHeight: '1.125rem' }],
        body: ['0.8125rem', { lineHeight: '1.25rem' }],
      },
      borderRadius: {
        panel: '16px',
        ctl: '10px',
        chip: '9999px',
      },
      maxWidth: {
        shell: '72rem',
      },
    },
  },
  plugins: [
    // `coarse:` applies only to touch-first pointers — the ≥44 px hit-area rule (design.md § Touch targets).
    plugin(({ addVariant }) => {
      addVariant('coarse', '@media (pointer: coarse)')
    }),
  ],
}
