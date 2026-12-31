/** @type {import('tailwindcss').Config} */
export default {
  content: ["./index.html", "./src/**/*.{svelte,js,ts}"],
  theme: {
    extend: {
      fontFamily: {
        sans: ['"Inter"', "ui-sans-serif", "system-ui", "-apple-system", '"Segoe UI"', "Roboto", "sans-serif"],
        mono: ['"JetBrains Mono"', '"Fira Code"', "ui-monospace", "SFMono-Regular", "Menlo", "Consolas", "monospace"],
      },
      colors: {
        ink: {
          950: "#080a0e",
          900: "#0c0f14",
          850: "#10141b",
          800: "#141922",
          750: "#19202b",
          700: "#1f2835",
          600: "#2b3646",
          500: "#3b4a5e",
        },
        fable: {
          50: "#effdf3",
          100: "#d9fbe2",
          200: "#b5f5c8",
          300: "#7deba4",
          400: "#45d87c",
          500: "#1fbe5e",
          600: "#14994b",
          700: "#13793e",
          800: "#145f34",
          900: "#124e2d",
        },
        amberx: {
          400: "#f6c453",
          500: "#e9a92f",
        },
      },
      boxShadow: {
        panel: "0 1px 0 0 rgba(255,255,255,0.03) inset, 0 10px 30px -18px rgba(0,0,0,0.8)",
        pop: "0 24px 70px -20px rgba(0,0,0,0.85)",
      },
      keyframes: {
        "fade-in": { from: { opacity: 0 }, to: { opacity: 1 } },
        "slide-up": { from: { opacity: 0, transform: "translateY(8px) scale(.985)" }, to: { opacity: 1, transform: "translateY(0) scale(1)" } },
        "slide-left": { from: { opacity: 0, transform: "translateX(18px)" }, to: { opacity: 1, transform: "translateX(0)" } },
        pulseDot: { "0%,100%": { opacity: 1, transform: "scale(1)" }, "50%": { opacity: 0.45, transform: "scale(.82)" } },
      },
      animation: {
        "fade-in": "fade-in .15s ease-out",
        "slide-up": "slide-up .18s cubic-bezier(.2,.8,.2,1)",
        "slide-left": "slide-left .2s cubic-bezier(.2,.8,.2,1)",
        "pulse-dot": "pulseDot 1.4s ease-in-out infinite",
      },
    },
  },
  plugins: [],
};
