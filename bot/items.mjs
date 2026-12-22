// Writes items.json, the short item list the bot searches.
import { readFileSync, writeFileSync } from 'node:fs';
const { items } = JSON.parse(readFileSync(new URL('../src-tauri/resources/items.json', import.meta.url)));
writeFileSync(new URL('items.json', import.meta.url), JSON.stringify(items.map((i) => [i.Product, i.Category, i.Quality, i.Paintable, i.CompatibleBodyName])));
