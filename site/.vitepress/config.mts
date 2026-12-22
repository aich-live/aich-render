// Shared VitePress configuration for npm libraries.
// Package metadata supplies the title, canonical origin and external links.
import { defineConfig } from "vitepress"
import pkg from "../../package.json"

const github = pkg.repository.url.replace(/^git\+/, "").replace(/\.git$/, "")

export default defineConfig({
  title: pkg.name,
  description: pkg.description,
  sitemap: { hostname: pkg.homepage },
  srcExclude: ["TEMPLATE.md"],
  themeConfig: {
    nav: [
      { text: "Guide", link: "/guide" },
      { text: "API", link: "/api" },
      { text: "Examples", link: "/examples" },
      { text: "Performance", link: "/benchmark" },
      { text: "Validation", link: "/validation" },
      { text: "GitHub", link: github },
      { text: "npm", link: `https://www.npmjs.com/package/${pkg.name}` },
    ],
    footer: { message: pkg.license },
  },
})
