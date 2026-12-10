# openmoody: escalera de ejercicios en Rust

Versión del 16 de noviembre de 2026, con SQLite como base de datos (el 22 de noviembre se añadieron `synchronous = NORMAL` en el ejercicio 3 y Litestream en el 12; el 30, las crates de `classify`, HEIC en el 7 y `dotenvy` en el 3). Es la misma escalera que `openmoody-ejercicios.md`, con las mismas rutas, el mismo esquema y los mismos criterios, pero hecha con las piezas de Rust. Además, cada tarjeta guarda el apodo de su autor (ejercicios 3, 5, 6 y 7), y el ejercicio 13, opcional, importa un tablero en otro. La de Go se queda como plan B: si antes de las prácticas de marzo no funcionan en Rust el login por link, la base de datos y el SSE (ejercicios 4, 5 y 8), se vuelve a ella, también con SQLite (en Go, con el driver `modernc.org/sqlite`).

Para todos los ejercicios:
- Rust estable con la edición 2024, que es la que pone `cargo init`. Si ya tienes `rust` de Homebrew, te vale.
- Las dependencias son solo las de la tabla. Añade cada una con `cargo add` cuando llegues al ejercicio que la usa.
- Pasa `cargo clippy` antes de enseñarme el código.
- El test de cada ejercicio te lo paso cuando llegues a él, igual que en la versión de Go.
- Nada de `unwrap()` en los handlers. Los errores se devuelven con `?` y se convierten en una respuesta HTTP (ejercicio 4).

| Crate | Para qué | Desde el ejercicio |
|---|---|---|
| `axum` 0.8 | rutas, extractores y SSE | 1 |
| `tokio` 1 (feature `full`) | el runtime async | 1 |
| `tower-http` 0.7 (features `fs` y `set-header`) | servir ficheros y la cabecera `noindex` | 1 |
| `url` 2 y `csscolorparser` 0.9 | `classify` | 2 |
| `image` 0.25 (sin features por defecto; en el 7, con `jpeg`) | formatos de imagen y codificar JPEG | 2 |
| `heif-oxide` 0.2 | decodificar HEIC | 7 |
| `serde` 1 (feature `derive`) y `serde_json` 1 | JSON | 5 |
| `sqlx` 0.9 (features `runtime-tokio` y `sqlite`) | SQLite, con consultas comprobadas al compilar | 3 |
| `dotenvy` 0.15 | cargar el `.env` al arrancar | 3 |
| `rand` 0.10 y `sha2` 0.11 | tokens y sus hashes | 4 |
| `tokio-stream` 0.1 (feature `sync`) | convertir canales en streams | 8 |
| `reqwest` 0.13, `regex` 1 y `html-escape` 0.3 | previews de enlaces | 9 |
| `base64` 0.23 y `subtle` 2 | Basic Auth | 10 |
| `zip` 9 (sin features por defecto, con `deflate-flate2-zlib-rs`) | exportar | 11 |

Quién hace cada ejercicio está en `docs/openmoody-reparto/reparto.typ`: el 3, 4, 5, 7 y 11 son de Javi. Antes del 4, Javi escribe y David revisa, sin implementarlos, `AppError`, `Role`, `Access`, `Item`, `hub::Evento` y las firmas de `hub::publish` y `preview::spawn`. Las dos funciones de David se dejan vacías (no con `todo!()`), porque Javi las llama desde el 5. Mientras Javi hace el 4, David hace el 8 con rutas provisionales (el `board_id` en la URL, sin token, y un POST de prueba que publica en el hub); cuando llegan el 4 y el 5, se cambian por `Access` y por las llamadas a `publish`.

### Tipos compartidos (decidido el 2026-12-10)

- `Role`: `View`, `Edit`, `Admin`, en ese orden. El mismo texto en minúsculas (`view`, `edit`, `admin`) en la base de datos, en la URL `/links/{role}` y en el JSON.
- `Access { board_id: i64, role: Role }`: el parámetro de ruta se llama `{token}` en todas las rutas. La búsqueda va en `access_for(&AppState, &str) -> Result<Access, AppError>` desde el 4; el extractor solo saca el token y la llama. Token desconocido: `NotFound`. El rol mínimo lo comprueba cada handler con `>=`.
- `AppError`: para empezar, `NotFound` (404), `Forbidden` (403), `BadRequest` (400) e `Internal` (500, con `From<sqlx::Error>`). El 404 se decide a mano: `fetch_optional` y `None` → `NotFound`; `RowNotFound` no se convierte solo. El cuerpo es JSON `{"error": "..."}` (formato que tiene que aceptar Adrián); el 500 escribe el error en el log y no manda el texto de sqlx. Cada uno añade sus variantes al llegar: 413 y 415 (Javi, 7), 401, 429 y 507 (David, 10).
- `Item`: `id`, `kind`, `content`, `author`, `title`, `image`; los tres últimos `Option<String>`, y `title` e `image` desde el 5 aunque no se rellenen hasta el 9. `kind` es el `Kind` de `detect.rs` (serde y sqlx en minúsculas, igual que el `CHECK`), y en el JSON se llama `type`. Sin `board_id`, `size_bytes` ni `created_at`. Con `Clone`.
- `hub::Evento`: `Add(Item)`, `Upd(Item)`, `Del(i64)`, `Gone`, con `Clone`. En el SSE: `add` y `upd` con el item en JSON, `del` con el id y `gone` sin datos.
- `hub::publish(&AppState, board_id: i64, ev: Evento)` y `preview::spawn(&AppState, board_id: i64, item_id: i64, url: String)`: ninguna es `async` ni devuelve nada; `spawn` clona el estado por dentro. Se llaman después de confirmar la escritura, nunca dentro de una transacción.
- `AppState { db, hub }` sigue en `main.rs`; el tipo del hub está en `hub.rs`. David añade el cliente de `reqwest` (9) y el limitador (10).
- Ficheros: `error.rs` común; `access.rs` (`Role`, `Access`, `access_for`) e `items.rs` (`Item`) de Javi; `hub.rs`, `preview.rs` y `detect.rs` de David.

---

## 1. Servir la web desde Rust

Objetivo: que `cargo run` sirva `index.html`, `index.css` y `js/` sin exponer el resto de la carpeta.

Piezas:
- `cargo init --name openmoody` en la raíz del repo. `main.go` y `go.mod` sobran. `detect_test.go` lo sustituyo por un test en Rust cuando llegues al 2.
- `#[tokio::main]` en `main`, que devuelve `Result<(), Box<dyn std::error::Error>>` para poder usar `?`.
- `axum::Router` con `route_service("/", ServeFile::new("index.html"))`, otro `route_service` para `/index.css` y `nest_service("/js", ServeDir::new("js"))`. `ServeFile` y `ServeDir` están en `tower_http::services`. En axum las rutas son exactas, así que no hace falta el `{$}` de Go.
- `tokio::net::TcpListener::bind("0.0.0.0:8080")` y `axum::serve(listener, app)`. Igual que `ListenAndServe` en Go, `serve(...).await` no vuelve mientras el servidor esté vivo: todo lo que configures va antes.
- En `.gitignore`: `target/` y `data/`.

Qué aprendes: `async`/`.await`, la diferencia entre un servicio (`ServeDir`) y un handler, y el operador `?`.

Funciona si:
- `http://localhost:8080` muestra el tablero igual que antes.
- `curl -i localhost:8080/Cargo.toml`, `curl -i localhost:8080/src/main.rs` y `curl -i localhost:8080/.git/HEAD` devuelven 404.
- `curl -i localhost:8080/js/main.js` devuelve 200 con `Content-Type: text/javascript`.

## 2. Detectar el tipo en Rust

Objetivo: `pub fn classify(s: &str) -> (Kind, String)` en `src/detect.rs` (con `mod detect;` en `main.rs`), con las reglas del JS más estos arreglos: `youtu.be`, `shorts` y `&t=` acaban en `/embed/ID`; las URL con `?query` cuentan como URL; solo se aceptan http y https.

Piezas:
- `enum Kind { Text, Url, Iframe, Img, Color }` con `#[derive(Debug, PartialEq, Clone, Copy)]`. En el 5 le añadirás `Serialize`.
- Sin regex: con `url`, `csscolorparser`, `image` y la librería estándar queda más claro.
- Las URL con `url::Url::parse`, `scheme()`, `host()`, `host_str()`, `path()`, `path_segments()` y `query_pairs()`. Devuelve el texto recortado, no `url.to_string()`, que normaliza y añade una `/` al final.
- Lo que llega sin esquema (`example.com`): se le pone `https://` delante y se parsea. Solo es una URL si `host()` es `url::Host::Domain` (no una IP: `3.14` se parsea como la IP 3.0.0.14) y la última etiqueta del dominio son dos letras o más.
- El color: `csscolorparser::parse(...).is_ok()`, pero solo si empieza por `#`, `rgb(`, `rgba(`, `hsl(` o `hsla(`; si no, `red` sería un color. Acepta también el hexadecimal con transparencia (`#rgba` y `#rrggbbaa`), así que decide qué hacer con el caso `#ffff` de la tabla.
- La imagen: `image::ImageFormat::from_path(url.path())` y `matches!` con los formatos que pinta cualquier navegador: Png, Jpeg, Gif, WebP, Avif, Bmp e Ico. TIFF y HEIC solo los pinta Safari, y TGA o EXR ninguno: esas URL se quedan como `Kind::Url`. Pon esa lista en una función aparte, porque el ejercicio 7 la reutiliza.
- El id de YouTube: 11 caracteres que cumplen `is_ascii_alphanumeric`, `_` o `-`.
- `str::trim`, `str::strip_prefix` y `Iterator::all`.

Qué aprendes: enums, `&str` frente a `String`, y `Option` con `match` y `if let`.

Funciona si: `cargo test` pasa la tabla de `src/detect/tests.rs`, que es la de `detect_test.go` pasada a Rust.

## 3. SQLite y el esquema

Objetivo: que la base de datos se cree con su esquema y que Rust se conecte a ella.

Qué tiene que tener el esquema (el SQL lo escribes tú, en una migración):
- `boards`: identificador, fecha de creación y `last_seen` (la última vez que alguien lo abrió).
- `links`: hash del token como clave primaria (`BLOB`), tablero y rol. El rol solo puede ser `view`, `edit` o `admin` (con un `CHECK`). Como mucho un link por rol y tablero (`UNIQUE`).
- `items`: identificador, tablero, tipo (con un `CHECK` sobre los cinco tipos), contenido, tamaño en bytes (`INTEGER`), autor y fecha. El autor es el apodo de quien lo pegó: puede ser nulo y, con un `CHECK`, tiene como mucho 32 caracteres.
- Al borrar un tablero se borran solos sus links y sus items (`ON DELETE CASCADE`).
- Los identificadores, `INTEGER PRIMARY KEY`, escrito exactamente así. Con `INT PRIMARY KEY` no se autonumeran y se quedan en `NULL` sin dar error.
- SQLite no tiene tipo fecha: van en `TEXT` con `DEFAULT CURRENT_TIMESTAMP`, que guarda `AAAA-MM-DD HH:MM:SS` en UTC. Con ese formato, ordenar y comparar como texto funciona.

Piezas:
- `cargo install sqlx-cli --no-default-features --features sqlite` instala el comando `sqlx`. `sqlx migrate add esquema` crea `migrations/<fecha>_esquema.sql`, y ahí va tu SQL.
- `DATABASE_URL=sqlite:data/openmoody.db` en un `.env` (añádelo al `.gitignore`; `data/` ya está desde el ejercicio 1). El comando `sqlx` y las macros lo leen solos, también desde el editor. `cargo run` no: la primera línea de `main` es `dotenvy::dotenv().ok();`, que lo carga si existe y no hace nada si no. En Docker (ejercicio 12) no hay `.env` y la variable llega desde `compose.yaml`.
- `mkdir data`, `sqlx database create` y `sqlx migrate run` crean el fichero y le aplican el esquema. Las macros comprueban cada consulta contra ese fichero al compilar, así que tiene que existir antes de `cargo build`.
- Al arrancar, las opciones de conexión: `SqliteConnectOptions::from_str(&url)?` (con `use std::str::FromStr`), `.create_if_missing(true)`, `.journal_mode(SqliteJournalMode::Wal)` y `.synchronous(SqliteSynchronous::Normal)`. Con WAL, las lecturas no esperan a las escrituras. Con `NORMAL`, el disco solo se fuerza al pasar el WAL a la base de datos y no en cada escritura: van más rápido, y si se va la luz se puede perder la última transacción, pero la base de datos no se corrompe. Litestream (ejercicio 12) lo necesita así. sqlx ya activa por su cuenta las claves foráneas y espera hasta 5 s si la base de datos está ocupada; WAL no lo activa.
- El pool: `SqlitePoolOptions::new().max_connections(5).connect_with(opciones)`.
- Después, `sqlx::migrate!().run(&pool).await?` aplica las migraciones que falten. Van dentro del binario, así que en el servidor el esquema se crea solo. Para cambiar el esquema no se toca una migración ya aplicada: se añade otra.
- El pool va en `struct AppState { db: SqlitePool }` con `#[derive(Clone)]`, que se pasa con `Router::with_state` y se recibe en los handlers con `State<AppState>`.

Qué aprendes: el modelo E-R llevado a SQL, las restricciones en la propia base de datos, las migraciones y el estado compartido de axum.

Funciona si:
- `sqlite3 data/openmoody.db .tables` muestra las tres tablas, más `_sqlx_migrations`, que es la de sqlx.
- Después de un `cargo run`, `sqlite3 data/openmoody.db 'PRAGMA journal_mode'` devuelve `wal`.
- Si `DATABASE_URL` apunta a una carpeta que no existe, `cargo run` sale con un error claro, no con un pánico.
- Insertar a mano un link con el rol `jefe` lo rechaza el `CHECK`.
- Borrar a mano un tablero borra sus links. La terminal de `sqlite3` no activa las claves foráneas: antes, `PRAGMA foreign_keys = ON;`.

## 4. Tableros y links

Objetivo: crear tableros y dar acceso por link según el rol.

Rutas (en axum 0.8 los parámetros van entre llaves: `/api/b/{token}`):
- `POST /new`: crea un tablero y su link de admin, y redirige con 303 a `/b/{token}` (`axum::response::Redirect::to` ya da 303). Solo se devuelve el link de admin; los demás los genera el admin cuando los necesita.
- `GET /api/b/{token}`: devuelve el rol de ese link y actualiza `last_seen`.
- `POST /api/b/{token}/links/{role}`: solo admin. Crea o sustituye el link de ese rol y devuelve la URL nueva. El link anterior deja de funcionar.
- `DELETE /api/b/{token}`: solo admin. Borra el tablero entero.

Reglas:
- Token: `Alphanumeric.sample_string(&mut rand::rng(), 26)` (con `rand::distr::{Alphanumeric, SampleString}`). En la base de datos se guarda `Sha256::digest(token.as_bytes())`, nunca el token.
- Un token desconocido da 404, no 403. Así nadie puede averiguar si un tablero existe.
- `enum Role { View, Edit, Admin }` con `#[derive(PartialEq, Eq, PartialOrd, Ord)]`. El orden sale del orden en que declaras las variantes, así que `role >= Role::Edit` funciona sin escribir nada más.
- La autorización va en un solo sitio: un extractor propio, `struct Access { board_id, role }`, que implementa `FromRequestParts<AppState>`. Los handlers que lo reciben como argumento ya llegan autorizados. Dentro, saca el token con `Path<HashMap<String, String>>` y no con `Path<String>`, porque algunas rutas tienen dos parámetros.
- Los errores: un `enum AppError` tuyo que implementa `IntoResponse` (el código HTTP de cada caso) y `From<sqlx::Error>`, para que `?` funcione dentro de los handlers.
- Crear el tablero y su link va en una transacción: `state.db.begin()`, cada consulta con `.execute(&mut *tx)` y al final `tx.commit()`. Si sales antes con `?`, la transacción se deshace sola al soltarse. Sustituir un link es un solo `INSERT ... ON CONFLICT (board_id, role) DO UPDATE`.
- Las consultas, con `sqlx::query!` y `sqlx::query_as!` y parámetros `?`, que se rellenan en el orden en que aparecen. Esas macros solo aceptan una cadena literal, así que una consulta construida con `format!` ni siquiera compila.

Qué aprendes: tokens como capacidad, hashes, transacciones, los traits `From` e `IntoResponse`, y la autorización en un único punto.

Funciona si:
- `curl -si -X POST localhost:8080/new` devuelve 303 con `Location: /b/...`.
- Con ese token, `POST .../links/view` devuelve un link de lectura.
- Usar el link de lectura para generar links da 403.
- Al regenerar el link de lectura, el viejo da 404.
- `SELECT * FROM links` no muestra ningún token en claro.

## 5. Items del tablero

Objetivo: la API de tarjetas, ya con `classify` del ejercicio 2.

Rutas:
- `GET /api/b/{token}/items`: rol de ver.
- `POST /api/b/{token}/items?apodo=Ana`: rol de editar. El cuerpo es texto; se clasifica y se inserta con `RETURNING`. El apodo es opcional.
- `DELETE /api/b/{token}/items/{id}`: rol de editar. La consulta lleva `WHERE id = ? AND board_id = ?`.

Piezas:
- El cuerpo como `String` (axum responde 400 si no es UTF-8) y `.layer(DefaultBodyLimit::max(1024 * 1024))` en esa ruta.
- `#[derive(Serialize)] struct Item` y la respuesta con `Json(item)`. `type` es palabra reservada en Rust: llama al campo `kind`, ponle `#[serde(rename = "type")]` y en el SQL usa `type AS kind`.
- `Path<(String, i64)>` para el token y el id.
- El apodo, con `Query<NuevoItem>` y `#[derive(Deserialize)] struct NuevoItem { apodo: Option<String> }`. Va en la URL y no en el cuerpo porque en el ejercicio 7 el cuerpo serán los bytes de la imagen. Se recorta con `trim`; si queda vacío, es `None`, y si pasa de 32 caracteres (`chars().count()`, no `len()`, que cuenta bytes), 400. No se puede comprobar que sea quien dice: sirve para saber quién puso qué, no como seguridad.
- No hace falta leer las fechas en Rust: ordena en SQL con `ORDER BY`. Si algún día las necesitas, sqlx tiene la feature `time`.
- Con SQLite, sqlx a veces no sabe si una columna puede ser nula (pasa mucho con `RETURNING`) y te la da como `Option`. Si tú sabes que no lo es, díselo en el SQL: `type AS "kind!"`.

Qué aprendes: IDOR. Sin el `board_id` en el `WHERE`, cualquiera con un link de edición borraría tarjetas de otros tableros cambiando el número.

Funciona si:
- `curl --data 'https://youtu.be/dQw4w9WgXcQ' .../items` devuelve un `iframe` con la URL `/embed/`.
- Con el link de lectura, el POST da 403.
- Borrar con tu link de edición el item de otro tablero da 404.
- `curl --data 'hola' '.../items?apodo=Ana'` devuelve el item con `"author": "Ana"`, y sin `?apodo=`, con `"author": null`.
- Un apodo de 33 caracteres da 400, y uno de 32 con `ñ` y tildes pasa.

## 6. El JS habla con la API

Objetivo: que la web funcione por tablero, sin `localStorage`.

Cambios:
- En Rust: `route_service("/b/{token}", ServeFile::new("index.html"))` sirve el mismo `index.html`.
- En `index.html`: rutas absolutas (`/index.css` y `/js/main.js`). Con las relativas, en `/b/abc` el navegador pediría `/b/index.css`.
- En la portada: un `<form method="post" action="/new">` con el botón "Nuevo tablero".
- En `main.js`: sacar el token de `location.pathname` y pedir el rol. Con el rol de ver no se escucha el pegado. Al cargar, `fetch` de los items. Al pegar, `fetch` con POST. Fuera los regex, `localStorage`, `FileReader`, `save`, `dbPush` y `transformYoutubeUrl`. `renderItem(item)` sale del `switch` de `drawBoard`.
- Solo con el rol de admin: un panel mínimo con "Generar link de ver" y "Generar link de editar", que se copian al portapapeles.
- En `fills.js`: solo importa `addCardToBoard`. `fillIframeCard` usa el contenido tal cual. Se arregla `fillImgCard`, que ahora recibe dos argumentos.
- El apodo: un `<input>` que se guarda en `localStorage`. Aquí sí vale, porque es una preferencia de ese navegador, no el tablero. Se manda en cada POST con `"?" + new URLSearchParams({ apodo })`. En la tarjeta, una etiqueta con el autor puesta con `textContent`, nunca con `innerHTML`: el apodo lo escribe cualquiera con el link de edición.

Funciona si:
- Desde la portada se crea un tablero.
- Al pegar texto, un enlace, un vídeo de YouTube o un `#hex`, sale la tarjeta y sigue ahí al recargar.
- Con el link de lectura se ve el tablero pero pegar no hace nada.
- Las imágenes por URL se ven.
- Con dos navegadores y un apodo distinto en cada uno, cada tarjeta muestra el suyo.
- El apodo `<img src=x onerror=alert(1)>` se ve como texto y no salta ningún aviso.

## 7. Imágenes pegadas

Objetivo: subir capturas y validarlas en el servidor.

Reglas:
- El handler de `POST .../items` pasa de recibir `String` a recibir `Bytes` y un `HeaderMap`. El límite de la ruta sube a 10 MB; si no es una imagen y pasa de 1 MB, das 413 tú, y si no, `String::from_utf8`.
- Si el `Content-Type` empieza por `image/`, el formato se decide por los primeros bytes, nunca por la cabecera ni por el nombre:
  - Primero HEIC: los bytes 4 a 11 son `ftypheic`, `ftypheix` o `ftypmif1`, con un patrón de slice sobre `&body[..]`. Va antes que lo siguiente porque la cabecera `ftyp` de HEIC se parece a la de AVIF. Se decodifica con `heif_oxide::decode_bytes_with` y unos `Limits`, se pasa a `image::RgbaImage::from_raw` y a `to_rgb8` (JPEG no tiene transparencia) y se guarda como JPEG con `JpegEncoder::new_with_quality(…, 85)`; en PNG una foto ocupa varias veces más. Todo dentro de `tokio::task::spawn_blocking`: decodificar ocupa la CPU durante segundos y pararía las demás peticiones.
  - El resto, con `image::guess_format(&body)`: si es uno de los formatos web del ejercicio 2 (reutiliza esa función), se guarda tal cual. Lo demás da 415.
  - Por qué HEIC: al copiar una foto desde el Finder llega el HEIC sin convertir (probado en Safari y Firefox, con `type` `image/heic`), y solo Safari lo pinta. Desde Fotos, macOS ya la convierte a JPEG.
- Se guardan en `DATA_DIR/img/` con un nombre aleatorio (como los tokens) y su extensión, usando `tokio::fs::write`. El contenido de la tarjeta es `/img/<nombre>` y su tamaño va a `size_bytes`. Crea la carpeta al arrancar con `tokio::fs::create_dir_all`.
- `nest_service("/img", ServeDir::new(...))` las sirve. `ServeDir` ya rechaza las rutas con `..`. Quien no tenga la URL no puede adivinarla, igual que los tokens.
- Al borrar un item se borra su fichero (`tokio::fs::remove_file`). Al borrar un tablero, primero se consultan sus imágenes, luego se borran los ficheros y después el tablero. Si lo haces al revés, el `CASCADE` se lleva los nombres.
- En JS: si se pega un archivo, `fetch` con `body: archivo` (el Content-Type lo pone el propio fetch).
- El apodo llega igual que en el ejercicio 5, por `?apodo=`. Como es el mismo handler, las imágenes también guardan su autor.

Qué aprendes: slices y patrones, a no fiarte de lo que dice el cliente y `spawn_blocking` para el trabajo de CPU.

Funciona si:
- Al pegar una captura sale la imagen.
- Una foto HEIC copiada desde el Finder se ve en Firefox y en Chrome, y si era vertical sigue vertical.
- `curl --data-binary @Cargo.toml -H 'Content-Type: image/png' ...` da 415.
- Al borrar el tablero, la carpeta `img/` queda sin sus ficheros.

## 8. Tiempo real por tablero (SSE)

Objetivo: que todos los que tienen abierto un tablero vean los cambios al momento.

Piezas:
- Un hub en `AppState`: `Arc<Mutex<HashMap<i64, broadcast::Sender<Evento>>>>`, donde `Evento` es el enum acordado antes del 4 (`Add(Item)`, `Upd(Item)`, `Del(i64)`, `Gone`) con `#[derive(Clone)]`, porque `broadcast` entrega una copia a cada receptor. Va con el `Mutex` de `std::sync` y el canal de `tokio::sync::broadcast` (por ejemplo, `broadcast::channel(64)`). El cerrojo se coge, se usa y se suelta antes de cualquier `.await`. Si intentas mantenerlo durante un `.await`, el compilador te lo impide con un error de `Send`.
- `GET /api/b/{token}/events` (rol de ver) devuelve `Sse<impl Stream<Item = Result<Event, Infallible>>>`. El receptor se convierte en stream con `tokio_stream::wrappers::BroadcastStream` y `StreamExt::filter_map`. Cada `Evento` se convierte en un `Event::default().event("add").data(json)`: el nombre sale de la variante y el JSON, de `serde_json::to_string`. Añade `.keep_alive(KeepAlive::default())`.
- Eventos con nombre: `add` (el item en JSON), `del` (el id) y `gone` (tablero borrado).
- El envío nunca bloquea: si un cliente va lento, `broadcast` le salta mensajes (le llega un `Lagged`) y los demás siguen. Es el `select` con `default` de Go, pero ya viene hecho.
- Al cerrarse la conexión, axum suelta el stream. Para enterarte, crea un `struct` guardián que implemente `Drop` y muévelo dentro del cierre de `filter_map`. En su `drop`, quita la entrada del hub si `receiver_count()` es 0 y escribe un log.
- En JS: `new EventSource(...)`. Las tarjetas se pintan al llegar el evento, también en quien pega; así no salen duplicadas.

Qué aprendes: tareas de tokio, `Arc<Mutex<_>>`, canales, streams, `Drop` y por qué el compilador se queja de `Send`. Es lo más difícil de la escalera.

Funciona si:
- Con `curl -N .../events` en una terminal y un POST en otra, el item aparece al instante.
- Dos navegadores con el mismo tablero se sincronizan, y otro tablero no recibe nada.
- Al cerrar `curl`, el log del guardián confirma que se liberó la entrada.

## 9. Previews de enlaces sin SSRF

Objetivo: que las tarjetas de URL muestren título e imagen sin que tu servidor se pueda usar para leer tu red.

Piezas:
- Dos columnas nuevas y opcionales en `items`: `title` e `image`.
- El POST responde enseguida. `tokio::spawn(async move { ... })` descarga la página, actualiza el item y emite un evento `upd` por el hub. Lo que metas en la tarea tiene que ser tuyo (`'static`) y `Send`: clona el `AppState` antes.
- Un único `reqwest::Client` en `AppState`, creado con `Client::builder()`:
  - `.timeout` de 5 s;
  - `.no_proxy()`: si no, reqwest usa las variables `HTTP_PROXY` del sistema y el que resuelve el DNS sería el proxy, no tu código;
  - `.dns_resolver(Arc::new(...))` con un tipo tuyo que implementa `reqwest::dns::Resolve`. Resuelve con `tokio::net::lookup_host` y se queda solo con las direcciones públicas. Si no queda ninguna, devuelve un error;
  - `.redirect(reqwest::redirect::Policy::custom(...))`: como mucho 3 redirecciones (`attempt.previous().len()`).
- El hueco que tiene Rust y Go no tenía: el resolver solo actúa con nombres. Una URL con la IP escrita a mano (`http://127.0.0.1:8080`) no pasa por él. Compruébalo antes de la petición y en cada redirección con `url.host()`, que distingue `Host::Ipv4` y `Host::Ipv6` de `Host::Domain`.
- `fn public_addr(ip: IpAddr) -> bool`. Rechaza loopback, privada, link-local, sin especificar, multicast y broadcast, y en IPv6 también `is_unique_local` e `is_unicast_link_local`. Las IPv4 dentro de IPv6 se sacan con `to_ipv4_mapped()` y se comprueban como IPv4. Falta 100.64.0.0/10, la de Tailscale: `is_shared` no es estable, así que va a mano con `octets()`. `is_global` tampoco es estable, por eso la lista.
- El cuerpo se lee con `resp.chunk().await` en un bucle, parando en 512 KB.
- `og:title`, `og:image` y `<title>` se sacan con `regex` y `html_escape::decode_html_entities`. La imagen solo si es http o https.

Qué aprendes: SSRF, la diferencia entre validar el texto de la URL y validar la IP a la que de verdad conectas, implementar un trait de otra librería y trabajo en segundo plano.

Funciona si (con el test de `public_addr` que te pasaré):
- Pegar `https://www.rust-lang.org` deja una tarjeta con título.
- Pegar `http://localtest.me:8080` o `http://169.254.169.254.nip.io/` no hace preview y deja un log de "bloqueado". Los dos dominios resuelven a IP internas.
- Pegar `http://127.0.0.1:8080` queda bloqueado sin pasar por el resolver.
- Pegar `https://httpbin.org/redirect-to?url=http://127.0.0.1:8080` queda bloqueado tras la redirección.

## 10. Límites de la instancia pública

Objetivo: que la demo aguante abierta sin convertirse en un almacén gratis.

Piezas:
- Contraseña opcional: si existe `MOODBOARD_PASSWORD`, `POST /new` pide Basic Auth. La cabecera la lees tú: `headers.get(header::AUTHORIZATION)`, `strip_prefix("Basic ")`, `base64::engine::general_purpose::STANDARD.decode`, `String::from_utf8` y `split_once(':')`. La contraseña se compara con `subtle::ConstantTimeEq` (`ct_eq(...).into()`). Si falla, 401 con `WWW-Authenticate: Basic realm="openmoody"`. Si la variable no existe, la instancia es abierta.
- Límite por IP en `POST /new` y `POST .../items`: un `HashMap<IpAddr, u32>` en un `Mutex`, que vacía cada minuto una tarea con `tokio::time::interval`. Por encima del límite, 429. La IP sale de `ConnectInfo<SocketAddr>`, que necesita arrancar con `app.into_make_service_with_connect_info::<SocketAddr>()`. Detrás de Caddy, la IP real va en `X-Forwarded-For`. Solo puedes fiarte de esa cabecera si la app no es accesible sin pasar por Caddy, así que publica su puerto solo en `127.0.0.1`.
- Caducidad: otra tarea con `interval` borra los tableros con `unixepoch(last_seen) < unixepoch() - ?`, con sus ficheros (mismo orden que en el ejercicio 7). `BOARD_TTL` va en segundos (7 días son 604800). La pasada es cada hora, o cada `BOARD_TTL` si es menor, para poder probarlo.
- Disco: antes de guardar una imagen, se suma `size_bytes` con `COALESCE(SUM(size_bytes), 0) AS "total!: i64"`. El `!` le dice a sqlx que no es nulo, y `: i64` el tipo, que con SQLite no siempre sabe deducir de una expresión. Si el tablero pasa de su límite, 413; si la instancia pasa de `MAX_TOTAL_MB`, 507.
- `SetResponseHeaderLayer::overriding` (de `tower_http::set_header`) en el `Router` entero añade `X-Robots-Tag: noindex` a todas las respuestas.
- En el pie de la web, un enlace `mailto:` para denunciar contenido.

Funciona si:
- Con la variable definida, el navegador pide la contraseña al pulsar "Nuevo tablero"; sin ella, no.
- Al crear 30 tableros seguidos con un bucle de `curl`, empiezan los 429.
- Con `BOARD_TTL=60`, un tablero sin visitas desaparece en la siguiente pasada.
- Con `MAX_TOTAL_MB=1`, la segunda captura da 507.

## 11. Exportar el tablero a formatos abiertos

Objetivo: descargar el tablero en un ZIP que se pueda abrir sin openmoody: en Obsidian (gratis), en Kinopio o en cualquier otra app compatible con JSON Canvas, o con cualquier editor de texto.

Qué lleva el ZIP, todo dentro de una carpeta `moody-<fecha>/`:
- `tablero.canvas`: [JSON Canvas 1.0](https://jsoncanvas.org/spec/1.0/), licencia MIT. Lo importan y exportan Obsidian, Kinopio, Flowchart Fun, hi-canvas, OrgPad, Charkoal e Ideaflip.
- `tablero.md`: las mismas tarjetas en Markdown y en orden. Es lo que se abre en cualquier sitio.
- `img/`: las imágenes subidas, tal cual y sin recomprimir. El resumen pide no alterar los colores.

Cómo se convierte cada tarjeta en un nodo de JSON Canvas:

| Tarjeta | Nodo | Campos |
|---|---|---|
| `text` | `text` | `text` = el contenido |
| `url`, `iframe`, `img` por URL externa | `link` | `url` = el contenido |
| `img` subida (`/img/...`) | `file` | `file` = `moody-<fecha>/img/<nombre>`. Obsidian lee la ruta desde la raíz de la bóveda, por eso lleva la carpeta |
| `color` | `text` | `text` = el hex y `color` = el hex (el formato acepta colores en hex) |

En todos los nodos:
- `id` es el id del item en texto, y `x`, `y`, `width`, `height` son enteros.
- Mientras no haya lienzo libre, las tarjetas van en una cuadrícula de 4 columnas de 400 × 400 con 20 de separación, la misma medida que el CSS.
- Van ordenadas por fecha. En JSON Canvas el primer nodo queda debajo de los demás.

En `tablero.md`:
- el texto, tal cual;
- los enlaces, como `<https://...>`;
- las imágenes subidas, como `![](img/<nombre>)` (aquí la ruta es relativa al `.md`);
- los colores, como `` `#ff5733` ``;
- una línea en blanco entre tarjetas.

Piezas:
- `GET /api/b/{token}/export` (rol de ver), con `Content-Disposition: attachment; filename="moody-<fecha>.zip"`. La fecha te la da SQLite con `date('now') AS "fecha!"`, sin añadir una librería de fechas.
- El crate `zip` es síncrono. Primero se leen los items de la base de datos y después se escribe el ZIP en `tokio::task::spawn_blocking` con `ZipWriter::new_stream`, que no necesita poder retroceder en el fichero. Escribe en un `struct` tuyo que implementa `std::io::Write` y manda cada trozo por un `tokio::sync::mpsc::channel(8)` con `blocking_send`. La respuesta es `Body::from_stream(ReceiverStream::new(rx))`. Como el canal tiene sitio para 8 trozos, si el cliente descarga despacio el hilo espera, y si corta la descarga `blocking_send` falla y el hilo termina.
- Dentro del hilo, las imágenes se leen con `std::fs::File` y `std::io::copy`, no con tokio. Van con `SimpleFileOptions::default().compression_method(CompressionMethod::Stored)`, porque ya están comprimidas y Deflate solo gastaría CPU; el texto va con `Deflated`.
- Los nodos con serde: un `struct Node` con los campos comunes y `#[serde(flatten)] kind: NodeKind`, y un `enum NodeKind { Text { text }, File { file }, Link { url } }` con `#[serde(tag = "type", rename_all = "lowercase")]`. `#[serde(skip_serializing_if = "Option::is_none")]` es el `omitempty` de Go, para `color`.
- Una función pura `to_canvas(items: &[Item], carpeta: &str) -> Canvas`, separada del handler. Es lo que comprueba el test.
- En el front: `<a href="/api/b/{token}/export" download>Exportar</a>`.

Qué aprendes: escribir en streaming, hilos frente a tareas async, implementar `Write`, y ajustar tus tipos a un formato JSON ajeno con serde.

Funciona si:
- Pasa el test de `to_canvas`, que te paso al llegar.
- Instalas Obsidian (es gratis), descomprimes el ZIP en una bóveda vacía y `tablero.canvas` se abre con las imágenes, los enlaces y los colores.
- `tablero.md` se ve bien en cualquier visor de Markdown, con las imágenes incluidas.
- Exportar un tablero con 50 capturas no hace subir la memoria del proceso. Míralo en el Monitor de Actividad mientras se descarga.

Para más adelante: [OCIF](https://github.com/ocwg/ocif-spec) (v0.7.0, candidata a recomendación desde marzo de 2026) quiere ser el formato común entre tldraw, Excalidraw y Obsidian. Todavía no he encontrado ninguna app que lo use. Si cuando lleguéis aquí ya lo usa alguna, puede ser el tercer archivo del ZIP.

## 12. Despliegue

Objetivo: un solo binario, una imagen de Docker y la demo con HTTPS en tu servidor.

Piezas:
- El front dentro del binario con `include_str!`: son cuatro archivos (`index.html`, `index.css`, `js/main.js` y `js/fills.js`), cada uno en su ruta con su `Content-Type`. Desaparecen el `ServeFile` y el `ServeDir` del ejercicio 1; solo queda el de `/img`. Si el front crece a muchos archivos, entonces `rust-embed`.
- sqlx sin base de datos al compilar: `cargo sqlx prepare` (sqlx-cli ya lo tienes del ejercicio 3) guarda las consultas comprobadas en `.sqlx/`, que va al repo. En Docker y en CI se compila con `SQLX_OFFLINE=true`.
- Un `Dockerfile` en dos etapas: compilar con la imagen `rust` y copiar el binario a `gcr.io/distroless/cc`. El binario de Rust enlaza con la glibc, así que `distroless/static` no lo arranca, y las dos etapas tienen que usar la misma versión de Debian. La imagen `cc` trae los certificados raíz que usa reqwest; con `scratch`, las previews del ejercicio 9 fallarían por TLS. Para no recompilar todo en cada cambio, `RUN --mount=type=cache` sobre el registro de cargo y `target/`. La primera compilación tarda varios minutos. SQLite va compilado dentro del binario, así que la imagen no necesita nada más.
- `compose.yaml` con el servicio `app`:
  - un volumen con nombre para `DATA_DIR`, donde van la base de datos y las imágenes, con `DATABASE_URL` apuntando dentro de él. Mejor que una carpeta del Mac montada, porque WAL no se lleva bien con sistemas de ficheros compartidos;
  - puerto `127.0.0.1:8080:8080`.
- Copias de seguridad continuas con Litestream (versión 0.5): un segundo servicio en `compose.yaml`, con la imagen `litestream/litestream` y el mismo volumen que la app, que sube los cambios de la base de datos a un bucket compatible con S3 (Cloudflare R2 y Backblaze B2 tienen plan gratuito). Por defecto los sube cada segundo, así que si se pierde el servidor se pierde como mucho ese último segundo. La configuración va en un `litestream.yml` con la ruta de la base de datos y la URL del bucket, y las claves del bucket en variables de entorno, nunca en el repo. Lo que pide ya lo cumple la app desde el ejercicio 3: WAL, `synchronous = NORMAL` y `busy_timeout` de 5 s, que sqlx pone por defecto. Nunca dos instancias escribiendo en la misma ruta del bucket.
- Litestream solo copia la base de datos. Las imágenes de `DATA_DIR/img` necesitan su propia copia, por ejemplo `rclone sync` al mismo bucket desde un cron. Para una copia puntual a mano, `sqlite3 openmoody.db ".backup copia.db"`: con la app en marcha no vale `cp`, porque con WAL lo último escrito puede estar todavía en el fichero `-wal`. Cómo restaurar (`litestream restore` en la máquina nueva, antes de arrancar la app, y después las imágenes) va en el `README`.
- En tu servidor, Caddy con `reverse_proxy` hacia la app, un dominio y HTTPS automático.
- GitHub Actions: `cargo clippy -- -D warnings`, `cargo test` y construir y publicar la imagen en GHCR, todo con `SQLX_OFFLINE=true`.
- Un `README` con cómo montarlo uno mismo: es el manual de administración de la memoria (apartado 10).

Funciona si:
- En una máquina limpia, `docker compose up -d` deja la app funcionando.
- `https://` con tu dominio carga, y los eventos SSE llegan al instante a través de Caddy.
- Las previews funcionan desde el contenedor.
- Al reiniciar, todo sigue ahí.
- Con la app escribiendo, en el bucket aparecen ficheros nuevos de Litestream a los pocos segundos.
- En una máquina limpia, restaurar la base de datos y las imágenes desde el bucket y hacer `docker compose up -d` devuelve los tableros con sus items y sus imágenes.
- Un push a `main` publica la imagen.

## 13 (opcional). Importar un tablero en otro

Objetivo: que cada uno reúna cosas en su propio tablero y luego las pase al del grupo, cada una con su autor.

Es para cuando funcionen el 4, el 5 y el 8. Si no da tiempo, va a la memoria como ampliación.

Ruta:
- `POST /api/b/{token}/import`: rol de editar en el tablero de destino. El cuerpo es el link del tablero de origen (`https://.../b/<token>`), y con un link de ver basta. El token se saca con `url::Url` y `path_segments()`, como en el ejercicio 2.

Reglas:
- El token de origen no viene en la ruta, así que el extractor `Access` no sirve tal cual. Saca a una función, `access_for(&state, token)`, la búsqueda que hace por dentro (hash del token y consulta), y úsala desde el extractor y desde aquí. Un link de origen desconocido da 404, como siempre.
- Importar un tablero en sí mismo da 400. Compara los `board_id`, no los tokens: el de origen puede ser el link de ver del mismo tablero.
- El orden importa, porque los ficheros no se deshacen con un rollback:
  1. Leer los items de origen y sumar sus `size_bytes`. Si el destino o la instancia pasan de su límite, 413 o 507, como en el ejercicio 10.
  2. Copiar cada imagen con un nombre nuevo (`tokio::fs::copy`). Si solo copiaras la fila, al borrar o caducar el tablero de origen el ejercicio 7 borraría el fichero y la imagen desaparecería también del grupo.
  3. Una sola transacción, corta, que inserta los items con su autor, y las imágenes con su nombre nuevo. Nada de copiar ficheros dentro de ella: en SQLite, mientras una transacción escribe, las demás escrituras esperan, y a los 5 s fallan.
  4. Si la transacción falla, borrar las copias del paso 2.
- Después del `commit`, un evento `add` por cada item importado, para que quien tenga abierto el tablero del grupo los vea sin recargar.
- En JS: si lo pegado es un link de un tablero de esta misma web (`new URL(texto).origin === location.origin` y la ruta empieza por `/b/`), se pregunta "¿Importar este tablero?" en vez de crear una tarjeta de enlace. Dónde se colocan las tarjetas importadas en el lienzo libre lo decide Adrián.

Qué aprendes: reutilizar la autorización fuera del extractor, combinar una transacción con ficheros (que un rollback no deshace) y por qué en SQLite las escrituras tienen que ser cortas.

Funciona si:
- Importar un tablero con texto, enlaces e imágenes deja en el destino las mismas tarjetas, con sus autores.
- Después de borrar el tablero de origen, las imágenes importadas se siguen viendo.
- Con un link de origen inventado da 404, y con el link de ver del propio tablero, 400.
- Otro navegador con el tablero del grupo abierto ve aparecer las tarjetas sin recargar.

---

## Fuera de esta escalera (parte de front, Adrián)

- El lienzo libre: mover, escalar y zoom táctil.
- Exportar a PNG y a PDF.
- Paleta automática y exportarla como variables CSS.
- Botón de pegar en Android y compartir desde otras apps (PWA con `share_target`). Necesita el HTTPS del ejercicio 12.
- Comentarios con apodo.
