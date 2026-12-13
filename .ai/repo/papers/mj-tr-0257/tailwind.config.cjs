/* Tailwind 3 with the Flowbite plugin (flowbite ^2.5 pairs with Tailwind 3) and Typography;
   compiled at build time and inlined, never the Play CDN. Colours come from CSS variables in
   src/input.css, so the light and dark themes are one set of classes. */
module.exports = {
  content: ['./src/template.html', './src/app.js', './src/models.js', './src/core.js', './src/content/*.js', './node_modules/flowbite/**/*.js'],
  theme: { extend: { fontFamily: { sans: ['Inter', 'system-ui', 'sans-serif'], serif: ['"Source Serif 4"', 'Georgia', 'serif'], mono: ['"JetBrains Mono"', 'ui-monospace', 'monospace'] } } },
  plugins: [require('flowbite/plugin'), require('@tailwindcss/typography')]
};
