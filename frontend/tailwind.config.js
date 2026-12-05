/** @type {import('tailwindcss').Config} */
export default {
  content: ["./index.html", "./src/**/*.{ts,tsx}"],
  theme: {
    extend: {
      colors: {
        surface: {
          950: "#070b17",
          900: "#0c1423",
          800: "#111e30",
          700: "#1a2c43",
          600: "#28445d",
        },
        accent: {
          teal: "#12d9e8",
          violet: "#b83fe5",
          pink: "#e85cdb",
        },
      },
      fontFamily: {
        sans: ["Inter", "system-ui", "sans-serif"],
        mono: ["JetBrains Mono", "ui-monospace", "monospace"],
      },
    },
  },
  plugins: [],
};
