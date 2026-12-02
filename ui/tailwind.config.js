/** @type {import('tailwindcss').Config} */
export default {
  content: ["./index.html", "./src/**/*.{vue,js,ts,jsx,tsx}"],
  theme: {
    extend: {
      colors: {
        ore: {
          dark: "#121316",
          card: "#1a1b1e",
          hover: "#25262b",
          border: "#2c2e33",
          accent: "#ff4e7e",
          accentHover: "#ff658f",
          purple: "#7950f2",
          text: "#c1c2c5",
          textBright: "#ffffff",
          textDim: "#909296"
        }
      }
    },
  },
  plugins: [],
};
