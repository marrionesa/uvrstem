# UVR Stem website

La landing está hecha con React, TypeScript y Vite. Muestra capturas de la aplicación y carga en «Probar online» el frontend compartido de `../frontend`; no mantiene una copia separada de esa interfaz.

## Desarrollo local

Instala dependencias una vez desde la raíz:

```sh
npm ci --prefix frontend
npm ci --prefix website-uvrstem
```

Inicia cada servidor en una terminal:

```sh
npm run dev --prefix frontend
npm run dev --prefix website-uvrstem
```

El frontend sirve en `http://localhost:5173/` y la landing en `http://localhost:5174/`. Abre la landing en el segundo puerto; su iframe de «Probar online» carga el frontend en el primero. Para procesar audio o abrir archivos locales hace falta ejecutar la aplicación de escritorio con Tauri.

La landing admite `VITE_APP_URL` como dirección alternativa del iframe. En desarrollo usa `http://localhost:5173/` por defecto. En el build de GitHub Pages, usa `/uvrstem/app/`.

## Publicación en GitHub Pages

`.github/workflows/ci-website.yml` genera y reúne dos builds en un único artefacto:

- La landing de esta carpeta, en la raíz del sitio.
- El frontend compartido de `../frontend`, servido en `/app/`.

Así, los cambios del frontend se reflejan en la aplicación embebida al reconstruir el sitio.
