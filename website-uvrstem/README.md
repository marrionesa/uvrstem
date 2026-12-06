# UVR Stem website

La landing se desarrolla en React, TypeScript y Vite. La aplicación que se muestra en «Probar online» no se copia en este proyecto: el workflow compila `frontend/` y publica su build en `/app/` dentro del mismo artefacto de GitHub Pages.

## Desarrollo local

```sh
npm ci
npm run dev
```

Para trabajar también en la aplicación embebida, arranca su servidor en otra terminal:

```sh
npm ci --prefix ../frontend
npm run dev --prefix ../frontend
```

La landing permite configurar la URL del iframe con `VITE_APP_URL`. En Pages se usa por defecto la ruta del mismo sitio (`/uvrstem/app/`).

## Publicación en GitHub Pages

`.github/workflows/ci-website.yml` genera dos builds:

- La landing de esta carpeta, en la raíz del sitio.
- El frontend compartido de `../frontend`, servido en `/app/`.

El workflow ensambla ambos resultados en un único artefacto. Los cambios del frontend se reflejan en la aplicación embebida al reconstruir el sitio, sin mantener una segunda copia de sus componentes.
