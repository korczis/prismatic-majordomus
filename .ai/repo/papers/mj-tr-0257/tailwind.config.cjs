module.exports = {
  content: ['./src/template.html', './src/app.js', './src/data.js', './node_modules/flowbite/**/*.js'],
  theme: { extend: { fontFamily: { display: ['"Space Grotesk"', 'Inter', 'sans-serif'], sans: ['Inter', 'system-ui', 'sans-serif'], mono: ['"JetBrains Mono"', 'ui-monospace', 'monospace'] } } },
  plugins: [require('flowbite/plugin'), require('@tailwindcss/typography')]
};
