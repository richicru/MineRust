//! Menús del juego (Fase 2 del roadmap): menú principal, menú de pausa
//! (tecla Esc, wiki Game Menu) y pantalla de opciones (sensibilidad del
//! ratón y FOV), con navegación por teclado (W/S/flechas, Enter/Esc) y por
//! ratón (hover + clic). La lógica de acciones es pura y testeable sin GL;
//! el dibujo y la lectura de entrada usan macroquad.

use macroquad::prelude::*;

use crate::save;

/// Pantallas del juego. El juego solo procesa física/entrada de mundo en
/// [`Screen::Playing`]; el resto son overlays 2D con el mundo congelado.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    /// Menú principal al arrancar: Jugar / Continuar / Opciones / Salir.
    MainMenu,
    /// Juego activo (incluye la pantalla de muerte como overlay).
    Playing,
    /// Menú de pausa (Esc): volver, opciones, guardar y salir, salir.
    Paused,
    /// Opciones (desde el menú principal o la pausa): sensibilidad y FOV.
    Options,
    /// Inventario del jugador (tecla E, Fase 4; wiki Inventory). El mundo
    /// queda congelado mientras está abierto.
    Inventory,
    /// Mesa de trabajo (Fase 5; wiki Crafting Table): rejilla 3x3. Se abre
    /// con el clic derecho sobre un bloque Crafting Table.
    CraftingTable,
    /// Horno (Fase 7; wiki Furnace): ranuras de entrada/combustible/salida,
    /// medida de llama y flecha de progreso. Se abre con el clic derecho
    /// sobre un bloque Furnace. Los hornos SIGUEN PROCESANDO mientras la
    /// GUI está abierta (el mundo resto queda congelado).
    Furnace,
    /// Cofre (Fase 12C; wiki Chest / Minecart with Chest): rejilla de 27
    /// ranuras. Se abre con el clic derecho sobre un bloque Chest o sobre
    /// una vagoneta con cofre (wiki: "an interface the same as a
    /// Chest's"). El mundo queda congelado mientras está abierta.
    Chest,
    /// Mesa de encantamiento (Fase 15A; wiki Enchanting): ranura de ítem
    /// (solo espada/pico/hacha/pala) + 3 opciones con nombre alienígena y
    /// nivel verde + inventario del jugador. Se abre con el clic derecho
    /// sobre un bloque Enchantment Table. El mundo queda congelado
    /// mientras está abierta.
    EnchantingTable,
    /// Mesa de brewing (Fase 15B; wiki Brewing Stand): 1 ranura de
    /// reactivo arriba + 3 de botellas abajo, burbujas animadas y barra
    /// de flecha de progreso. Se abre con el clic derecho sobre un
    /// bloque Brewing Stand. La mesa SIGUE DESTILANDO mientras la GUI
    /// está abierta (mismo criterio que el horno — wiki: la flecha se
    /// ve llenarse mientras se espera).
    BrewingStand,
    /// Créditos del End (Fase 14C; wiki The End): al pisar el portal de
    /// salida del End se muestra el texto final. El mundo queda
    /// congelado; Espacio/Enter/clic lo salta y el jugador vuelve al
    /// spawn del Overworld. OJO: el texto es ORIGINAL — el End Poem de
    /// Mojang es un asset del juego y no se distribuye (simplificación
    /// documentada en el ROADMAP 14C: también se recorta su duración).
    Credits,
    /// Fin de juego hardcore (Fase 17A; wiki Hardcore): «When the player
    /// dies, the game over screen only offers a button to delete the
    /// world save instead of survival mode's Respawn or Title menu
    /// buttons» — overlay oscuro + UN botón («Borrar el mundo»). SIN
    /// botón de respawn NI de menú de título (salir = cerrar la
    /// ventana; documentado). El mundo queda congelado detrás.
    GameOver,
    /// Árbol de logros (Fase 17D; wiki Achievement): rejilla de
    /// iconos con líneas de prerrequisito. Se abre desde el botón
    /// «Logros» del menú de pausa; Esc/«Volver» vuelve a la PAUSA
    /// (la wiki 2011 no especifica la tecla de acceso — fill-in
    /// documentado en ROADMAP 17D §5). El mundo queda congelado.
    Achievements,
    /// Lista de mundos guardados (varios mundos con nombre + versión
    /// del juego con la que se guardó cada uno). Se abre desde el menú
    /// principal («Mundos guardados»); W/S o ratón selecciona, Enter o
    /// clic carga y Esc vuelve.
    Worlds,
    /// Entrada de nombre para crear un mundo nuevo o «Guardar como...».
    /// El propósito y el texto viven en `Boot::name_purpose` /
    /// `Boot::name_input`.
    WorldName,
    /// Multijugador: campo de dirección de servidor y acciones Conectar /
    /// Crear servidor local y jugar. La lógica de red vive en `net.rs`.
    Multiplayer,
    /// Confirmación de sobrescritura de un mundo con nombre existente
    /// (colisión al crear un mundo nuevo con ese nombre). Dos botones:
    /// «Sobrescribir y jugar» y «Cancelar» (seleccionado por defecto).
    ConfirmOverwrite,
}

impl Screen {
    /// Nombre corto para el reporte de estado de la IA.
    pub fn name(self) -> &'static str {
        match self {
            Screen::MainMenu => "menu",
            Screen::Playing => "playing",
            Screen::Paused => "paused",
            Screen::Options => "options",
            Screen::Inventory => "inventory",
            Screen::CraftingTable => "crafting",
            Screen::Furnace => "furnace",
            Screen::Chest => "chest",
            Screen::EnchantingTable => "enchanting",
            Screen::BrewingStand => "brewing",
            Screen::Credits => "credits",
            // Fase 17A: el campo "screen" de STATE expone "game_over".
            Screen::GameOver => "game_over",
            // Fase 17D: el árbol de logros se abre desde la pausa.
            Screen::Achievements => "achievements",
            // Lista de mundos guardados con nombre y versión.
            Screen::Worlds => "worlds",
            // Entrada de nombre (nuevo mundo / guardar como).
            Screen::WorldName => "world_name",
            Screen::Multiplayer => "multiplayer",
            Screen::ConfirmOverwrite => "confirm",
        }
    }
}

/// Propósito de la pantalla [`Screen::WorldName`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NamePurpose {
    NewSurvival,
    NewCreative,
    NewHardcore,
    SaveAs,
}

impl NamePurpose {
    pub fn title(self) -> &'static str {
        match self {
            NamePurpose::NewSurvival => "Nuevo mundo",
            NamePurpose::NewCreative => "Nuevo mundo creativo",
            NamePurpose::NewHardcore => "Nuevo mundo hardcore",
            NamePurpose::SaveAs => "Guardar como...",
        }
    }
    pub fn confirm_label(self) -> &'static str {
        match self {
            NamePurpose::SaveAs => "Guardar",
            _ => "Crear mundo",
        }
    }
    pub fn default_prefix(self) -> &'static str {
        match self {
            NamePurpose::NewSurvival => "Mundo",
            NamePurpose::NewCreative => "Mundo creativo",
            NamePurpose::NewHardcore => "Mundo hardcore",
            NamePurpose::SaveAs => "Mundo",
        }
    }
    pub fn is_save_as(self) -> bool {
        self == NamePurpose::SaveAs
    }
}

/// Acciones de menú (independientes de la pantalla que las origina).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MenuAction {
    None,
    /// Jugar: mundo nuevo en supervivencia.
    Play,
    /// Mejora 1 (17-dic-2026): jugar un mundo nuevo en MODO CREATIVO
    /// (vuelo con F, invulnerable, bloques infinitos, sin hambre).
    PlayCreative,
    /// Fase 17A (wiki Hardcore): jugar un mundo hardcore (variante de
    /// Survival sin respawn). Sobrescribe la ranura única igual que
    /// `Play` (comportamiento ya establecido; documentado).
    PlayHardcore,
    /// Fase 17A (wiki Hardcore): SOLO desde la pantalla de fin de
    /// juego — borra el archivo de guardado (`boot.save_path`) y
    /// vuelve al menú principal. «the game over screen only offers a
    /// button to delete the world save».
    DeleteWorld,
    /// Continuar: cargar el mundo guardado.
    Continue,
    /// Abrir Opciones (recuerda a dónde volver).
    OpenOptions,
    /// Volver desde Opciones a la pantalla de origen.
    BackFromOptions,
    /// Salir de la aplicación.
    QuitApp,
    /// Volver al juego desde la pausa.
    Resume,
    /// Guardar el mundo y salir.
    SaveAndQuit,
    /// Guardar el mundo ahora mismo sin salir (se queda en pausa).
    SaveNow,
    /// Abrir la pantalla de nombre «Guardar como...» desde la pausa.
    OpenSaveAs,
    /// Salir sin guardar.
    QuitNoSave,
    /// Abrir la lista de mundos guardados desde el menú principal.
    OpenWorlds,
    /// Volver de la lista de mundos al menú principal.
    BackFromWorlds,
    /// Cargar el mundo seleccionado en la lista.
    LoadSelectedWorld,
    /// Confirmar el nombre escrito en [`Screen::WorldName`].
    ConfirmWorldName,
    /// Cancelar la pantalla de nombre.
    CancelWorldName,
    /// Abrir la pantalla Multijugador desde el menú principal.
    OpenMultiplayer,
    /// Conectar al servidor indicado en el campo de dirección.
    ConnectServer,
    /// Crear un servidor local en segundo plano y conectarse a él.
    HostLocalServer,
    /// Copiar el enlace de invitación `minerust://` actual al portapapeles.
    CopyInvite,
    /// Reconectar al servidor guardado más reciente (o a los campos actuales).
    ReconnectServer,
    /// Desconectar de la partida multijugador y volver al menú principal.
    DisconnectServer,
    /// Cancelar/volver de Multijugador al menú principal.
    BackFromMultiplayer,
    /// Fase 17D (wiki Achievement): abrir el árbol de logros desde la
    /// pausa («Logros»). La wiki 2011 no especifica la vía de acceso
    /// — el botón de pausa es el fill-in documentado (ROADMAP 17D §5).
    OpenAchievements,
    /// Fase 17D: volver de la pantalla de logros a la PAUSA (Esc o el
    /// botón «Volver» del árbol).
    BackFromAchievements,
    SensDown,
    SensUp,
    FovDown,
    FovUp,
    /// Optimización (17-dic-2026): límite de FPS del bucle (30/60/120/
    /// ilimitado) y escala de render del mundo (50/75/100 %).
    FpsDown,
    FpsUp,
    ScaleDown,
    ScaleUp,
    /// Fase 1 shaders opcionales: ciclar Clásico ↔ Mejorado.
    GraphicsCycle,
    /// Mejora 2 (wiki Difficulty): ciclar Pacífico → Fácil → Normal → Difícil.
    DifficultyCycle,
    /// Modo 1 jugador (v28): activar/desactivar trucos/comandos en la
    /// partida actual (botón «Trucos: SÍ/NO» del menú de pausa).
    CheatsToggle,
    /// Corrección A1: el jugador confirmó en `Screen::ConfirmOverwrite`
    /// que quiere empezar un mundo nuevo aunque exista una partida
    /// guardada. Crea el mundo (normal o hardcore según
    /// `Boot::pending_hardcore`).
    ConfirmNewWorld,
    /// Corrección A1: cancelar la confirmación y volver al menú principal
    /// sin tocar el guardado.
    CancelConfirm,
}

/// Botón del menú: etiqueta y acción.
#[derive(Clone, Copy)]
pub struct MenuButton {
    pub label: &'static str,
    pub action: MenuAction,
}

/// Geometría de los botones (ancho/alto/sepación) y posición del botón `i`.
const BTN_W: f32 = 340.0;
const BTN_H: f32 = 42.0;
const BTN_GAP: f32 = 12.0;

/// Lista de botones de la pantalla dada. El menú principal solo muestra
/// "Continuar" si existe un archivo de guardado.
pub fn buttons_for(screen: Screen, save_exists: bool) -> Vec<MenuButton> {
    buttons_for_network(screen, save_exists, false)
}

/// Botones según la pantalla y si hay una partida multijugador conectada.
/// En pausa multijugador se sustituyen las opciones de guardado local por
/// «Desconectar del servidor».
pub fn buttons_for_network(screen: Screen, save_exists: bool, connected: bool) -> Vec<MenuButton> {
    if screen == Screen::Paused && connected {
        return vec![
            MenuButton { label: "Volver al juego", action: MenuAction::Resume },
            MenuButton { label: "Opciones", action: MenuAction::OpenOptions },
            MenuButton { label: "Logros", action: MenuAction::OpenAchievements },
            MenuButton { label: "Desconectar del servidor", action: MenuAction::DisconnectServer },
        ];
    }
    buttons_for_impl(screen, save_exists)
}

fn buttons_for_impl(screen: Screen, save_exists: bool) -> Vec<MenuButton> {
    match screen {
        Screen::MainMenu => {
            // Corrección B1: se usa el separador «·» (presente en la
            // fuente por defecto) en lugar de la raya «—» (glifo ausente
            // que se pintaba como recuadro □).
            let mut v = vec![MenuButton {
                label: "Jugar · nuevo mundo",
                action: MenuAction::Play,
            }];
            // Fase 17A (wiki Hardcore trivia): «In the world selection
            // screen, Hardcore mode is written in red» — el clon no
            // tiene selección de mundos (ranura única), así que el
            // label del ítem hardcore va en ROJO (fiel al espíritu;
            // documentado).
            v.push(MenuButton {
                label: "Jugar · mundo creativo",
                action: MenuAction::PlayCreative,
            });
            v.push(MenuButton {
                label: "Jugar · mundo hardcore",
                action: MenuAction::PlayHardcore,
            });
            v.push(MenuButton {
                label: "Mundos guardados",
                action: MenuAction::OpenWorlds,
            });
            v.push(MenuButton {
                label: "Multijugador",
                action: MenuAction::OpenMultiplayer,
            });
            if save_exists {
                v.push(MenuButton {
                    label: "Continuar mundo guardado",
                    action: MenuAction::Continue,
                });
            }
            v.push(MenuButton {
                label: "Opciones",
                action: MenuAction::OpenOptions,
            });
            v.push(MenuButton {
                label: "Salir",
                action: MenuAction::QuitApp,
            });
            v
        }
        Screen::Paused => vec![
            MenuButton {
                label: "Volver al juego",
                action: MenuAction::Resume,
            },
            MenuButton {
                label: "Opciones",
                action: MenuAction::OpenOptions,
            },
            // Fase 17D (wiki Achievement): el botón «Logros» abre el
            // árbol. Posición fiel al menú de pausa vanilla Beta 1.9 /
            // 1.0 (tras Opciones, antes de Guardar y salir).
            MenuButton {
                label: "Logros",
                action: MenuAction::OpenAchievements,
            },
            // Modo 1 jugador (v28): activar/desactivar trucos y comandos.
            // El dibujo sustituye la etiqueta por «Trucos: SÍ/NO» según
            // el estado (mismo patrón que Dificultad/Gráficos).
            MenuButton {
                label: "Trucos: NO",
                action: MenuAction::CheatsToggle,
            },
            // Varios mundos con nombre: guardar sin salir y guardar una
            // copia bajo otro nombre.
            MenuButton {
                label: "Guardar mundo",
                action: MenuAction::SaveNow,
            },
            MenuButton {
                label: "Guardar como...",
                action: MenuAction::OpenSaveAs,
            },
            MenuButton {
                label: "Guardar y salir",
                action: MenuAction::SaveAndQuit,
            },
            MenuButton {
                label: "Salir sin guardar",
                action: MenuAction::QuitNoSave,
            },
        ],
        Screen::Options => vec![
            // Corrección B1: signo menos ASCII «-» (el «−» U+2212 no
            // existe en la fuente por defecto y salía como recuadro □).
            MenuButton {
                label: "Sensibilidad -",
                action: MenuAction::SensDown,
            },
            MenuButton {
                label: "Sensibilidad +",
                action: MenuAction::SensUp,
            },
            MenuButton {
                label: "FOV -",
                action: MenuAction::FovDown,
            },
            MenuButton {
                label: "FOV +",
                action: MenuAction::FovUp,
            },
            MenuButton {
                label: "Límite FPS -",
                action: MenuAction::FpsDown,
            },
            MenuButton {
                label: "Límite FPS +",
                action: MenuAction::FpsUp,
            },
            MenuButton {
                label: "Escala render -",
                action: MenuAction::ScaleDown,
            },
            MenuButton {
                label: "Escala render +",
                action: MenuAction::ScaleUp,
            },
            MenuButton {
                label: "Gráficos: Clásico",
                action: MenuAction::GraphicsCycle,
            },
            MenuButton {
                label: "Dificultad: Normal",
                action: MenuAction::DifficultyCycle,
            },
            MenuButton {
                label: "Volver",
                action: MenuAction::BackFromOptions,
            },
        ],
        // Corrección A1: confirmación antes de crear un mundo nuevo si
        // ya existe una partida guardada. El botón seguro («Cancelar»)
        // es el seleccionado por defecto (ver `interactive_menu_step`).
        Screen::ConfirmOverwrite => vec![
            MenuButton {
                label: "Sobrescribir y jugar",
                action: MenuAction::ConfirmNewWorld,
            },
            MenuButton {
                label: "Cancelar",
                action: MenuAction::CancelConfirm,
            },
        ],
        // Fase 17A (wiki Hardcore): el fin de juego OFFRECE UN ÚNICO
        // botón — «only offers a button to delete the world save
        // instead of survival mode's Respawn or Title menu buttons».
        Screen::GameOver => vec![MenuButton {
            label: "Borrar el mundo",
            action: MenuAction::DeleteWorld,
        }],
        Screen::Playing
        | Screen::Inventory
        | Screen::CraftingTable
        | Screen::Furnace
        | Screen::Chest
        // Fase 14C: los créditos se dibujan desde main.rs (texto
        // original) y se saltan con Espacio/Enter/clic.
        // Fase 15A: la mesa de encantamiento se dibuja desde
        // inventory_ui::draw_enchanting. Fase 15B: la mesa de brewing
        // desde inventory_ui::draw_brewing.
        // Fase 17D: el árbol de logros se dibuja desde
        // achievements::draw_tree y procesa su propia entrada
        // (handle_tree_input: Esc vuelve a la pausa).
        | Screen::EnchantingTable
        | Screen::BrewingStand
        | Screen::Credits
        | Screen::Achievements
        | Screen::Worlds
        | Screen::WorldName
        | Screen::Multiplayer => Vec::new(),
    }
}

/// Optimización (17-dic-2026): valores seleccionables del límite de
/// FPS (0 = ilimitado; por defecto 60 como [`crate::TARGET_FPS`]) y de
/// la escala de render del mundo 3D (porcentaje del tamaño de ventana).
pub const FPS_LEVELS: [u32; 4] = [30, 60, 120, 0];
pub const RENDER_SCALE_LEVELS: [u32; 3] = [50, 75, 100];

/// Siguiente/anterior límite de FPS en [`FPS_LEVELS`]; los valores
/// desconocidos se tratan como el índice de 60.
pub fn fps_limit_step(current: u32, up: bool) -> u32 {
    let idx = FPS_LEVELS.iter().position(|&v| v == current).unwrap_or(1);
    let next = if up {
        (idx + 1).min(FPS_LEVELS.len() - 1)
    } else {
        idx.saturating_sub(1)
    };
    FPS_LEVELS[next]
}

/// Siguiente/anterior porcentaje de [`RENDER_SCALE_LEVELS`].
pub fn render_scale_step(current: u32, up: bool) -> u32 {
    let idx = RENDER_SCALE_LEVELS
        .iter()
        .position(|&v| v == current)
        .unwrap_or(RENDER_SCALE_LEVELS.len() - 1);
    let next = if up {
        (idx + 1).min(RENDER_SCALE_LEVELS.len() - 1)
    } else {
        idx.saturating_sub(1)
    };
    RENDER_SCALE_LEVELS[next]
}

/// Texto del límite de FPS para la pantalla de opciones (0 = «Ilimitado»).
pub fn fps_limit_label(limit: u32) -> String {
    if limit == 0 {
        "Ilimitado".to_string()
    } else {
        limit.to_string()
    }
}

/// Rectángulo del botón `i` de `n` centrados verticalmente en la pantalla.
/// En ventanas bajas (p. ej. 1024×600, pantalla completa en portátiles o
/// ventana redimensionada) con muchos botones (Opciones: 11) el reparto
/// normal dejaría el título cortado por arriba: si el bloque cabe desplazado
/// debajo del título se conserva el alto normal; si no, se compactan alto y
/// separación dinámicamente para que título, subtítulo, botones y ayuda
/// sigan cabiendo.
pub fn button_rect(i: usize, n: usize, sw: f32, sh: f32) -> Rect {
    let total = n as f32 * BTN_H + (n.saturating_sub(1)) as f32 * BTN_GAP;
    let normal_y0 = (sh - total) / 2.0 + 20.0;
    let (h, gap, y0) = if normal_y0 < 108.0 && n > 0 {
        // Margen inferior para que la línea de ayuda (baseline sh-24) no
        // quede pegada al último botón.
        let bottom_limit = sh - 42.0;
        let avail = (bottom_limit - 108.0).max(1.0);
        if n as f32 * BTN_H <= avail {
            // Caben todos con alto normal: se reparte el hueco restante
            // como separación (sin superar BTN_GAP).
            let gap = if n > 1 {
                ((avail - n as f32 * BTN_H) / (n.saturating_sub(1)) as f32)
                    .min(BTN_GAP)
                    .max(2.0)
            } else {
                0.0
            };
            (BTN_H, gap, 108.0f32)
        } else {
            let gap = 8.0f32;
            let avail_compact = (bottom_limit - 112.0).max(1.0);
            let h = ((avail_compact - (n.saturating_sub(1)) as f32 * gap) / n as f32)
                .floor()
                .clamp(28.0, 36.0);
            (h, gap, 112.0f32)
        }
    } else {
        (BTN_H, BTN_GAP, normal_y0)
    };
    Rect {
        x: (sw - BTN_W) / 2.0,
        y: y0 + i as f32 * (h + gap),
        w: BTN_W,
        h,
    }
}

/// Corrección B3: línea base del título (fuente 52 px) calculada a partir
/// del borde superior REAL del primer botón, para que el título nunca lo
/// pise (antes se usaba `sh/2 - 110`, que con 5 botones u Opciones quedaba
/// dentro del botón). Con subtítulo se sube más para dejarle sitio.
pub fn title_baseline(first_button_y: f32, has_sub: bool) -> f32 {
    if has_sub {
        first_button_y - 56.0
    } else {
        first_button_y - 24.0
    }
}

/// Corrección B3: línea base del subtítulo (valores de Opciones, aviso de
/// confirmación o contexto de Game Over): justo encima del primer botón y
/// por debajo del título. Antes estaba en `sh/2 - 72` y el primer botón la
/// tapaba por completo.
pub fn subtitle_baseline(first_button_y: f32) -> f32 {
    first_button_y - 18.0
}

/// Corrección B1/A1/C6: texto de ayuda inferior según la pantalla. Game
/// Over tiene ayuda propia (el teclado está desactivado a propósito y Esc
/// no hace nada: solo vale el clic en «Borrar el mundo»). Todas las cadenas
/// evitan «—» y «−» (glifos ausentes en la fuente por defecto).
pub fn menu_hint(screen: Screen) -> &'static str {
    match screen {
        Screen::GameOver => "Haz clic en «Borrar el mundo» para eliminar la partida y volver al menú",
        Screen::ConfirmOverwrite => "W/S o ratón: seleccionar · Enter o clic: activar · Esc: cancelar",
        Screen::Worlds => "W/S o ratón: seleccionar · Enter o clic: cargar · Esc: volver",
        Screen::WorldName => "Escribe el nombre · Tab o clic en Trucos: SÍ/NO · Ctrl+V/Cmd+V: pegar · Enter: confirmar · Esc: cancelar",
        Screen::Multiplayer => "Tab: cambiar campo · Ctrl+V/Cmd+V o Shift+Insert: pegar · Ctrl+A: borrar · Enter: conectar · Esc: volver",
        _ => "W/S o ratón: seleccionar · Enter o clic: activar · Esc: volver",
    }
}

/// Corrección A1: ¿la acción elegida en el menú interactivo debe pasar
/// antes por la pantalla de confirmación de sobrescritura? Solo al pulsar
/// «Jugar» (normal o hardcore) desde el menú principal existiendo ya una
/// partida guardada. El comando IA `menu play` no pasa por aquí.
pub fn needs_overwrite_confirm(screen: Screen, action: MenuAction, save_exists: bool) -> bool {
    screen == Screen::MainMenu
        && save_exists
        && matches!(
            action,
            MenuAction::Play | MenuAction::PlayCreative | MenuAction::PlayHardcore
        )
}

/// Corrección A1: envoltorio de `handle_menu_input` para la entrada
/// INTERACTIVA (teclado/ratón del bucle principal). Si el jugador pulsa
/// «Jugar — nuevo mundo» o «Jugar — mundo hardcore» habiendo guardado,
/// no arranca el mundo: abre `Screen::ConfirmOverwrite` con «Cancelar»
/// preseleccionado (`menu_sel = 1`) y recuerda si era hardcore. El resto
/// de acciones se devuelven tal cual para `apply_action`.
pub fn interactive_menu_step(boot: &mut crate::Boot) -> MenuAction {
    match boot.screen {
        Screen::Worlds => return handle_worlds_input(boot),
        Screen::WorldName => return handle_world_name_input(boot),
        Screen::Multiplayer => return handle_multiplayer_input(boot),
        _ => {}
    }
    let action = handle_menu_input(boot);
    // Varios mundos con nombre: pulsar «Jugar» (normal/creativo/hardcore)
    // desde el menú principal abre la pantalla de nombre con un nombre
    // sugerido libre; ya no pisa la partida clásica. El comando IA
    // `menu play` sigue llamando a apply_action(Play) y crea el mundo
    // directamente con nombre automático.
    if boot.screen == Screen::MainMenu {
        let purpose = match action {
            MenuAction::Play => Some(NamePurpose::NewSurvival),
            MenuAction::PlayCreative => Some(NamePurpose::NewCreative),
            MenuAction::PlayHardcore => Some(NamePurpose::NewHardcore),
            _ => None,
        };
        if let Some(purpose) = purpose {
            open_world_name_screen(boot, purpose);
            return MenuAction::None;
        }
    }
    let save_exists = save::save_exists(&boot.save_path);
    if needs_overwrite_confirm(boot.screen, action, save_exists) {
        boot.pending_hardcore = action == MenuAction::PlayHardcore;
        boot.pending_creative = action == MenuAction::PlayCreative;
        boot.screen = Screen::ConfirmOverwrite;
        boot.menu_sel = 1; // «Cancelar»: evita Enter-Enter accidentales.
        return MenuAction::None;
    }
    action
}

/// Abre la lista de mundos guardados recargándola de disco.
pub fn open_worlds(boot: &mut crate::Boot) {
    boot.worlds = save::list_saves();
    boot.worlds_sel = 0;
    boot.worlds_scroll = 0;
    boot.screen = Screen::Worlds;
    boot.menu_sel = 0;
    boot.menu_error = None;
    boot.menu_notice = None;
    // Si el archivo clásico no trae metadatos, la lista ya lo etiqueta
    // como «sin versión registrada».
    if boot.worlds.is_empty() {
        boot.menu_error = None;
    }
}

/// Abre la pantalla de entrada de nombre para crear un mundo o guardar
/// como. Se prerrellena con un nombre libre (nuevo mundo) o con el
/// nombre actual (Guardar como...).
pub fn open_world_name_screen(boot: &mut crate::Boot, purpose: NamePurpose) {
    boot.screen = Screen::WorldName;
    boot.name_purpose = purpose;
    boot.name_input = if purpose.is_save_as() {
        boot.world_name.clone()
    } else {
        save::next_world_name_in(save::SAVES_DIR, purpose.default_prefix())
    };
    boot.menu_sel = 0;
    boot.menu_error = None;
    boot.menu_notice = None;
    boot.pending_cheats = false;
}

fn worlds_max_rows(sh: f32) -> usize {
    (((sh - 290.0) / 60.0).floor() as isize).clamp(1, 7) as usize
}

fn world_row_rect(i: usize, sw: f32, _sh: f32) -> Rect {
    let w = (sw - 120.0).min(900.0).max(320.0);
    Rect {
        x: (sw - w) / 2.0,
        y: 128.0 + i as f32 * 60.0,
        w,
        h: 54.0,
    }
}

fn name_button_rects(sw: f32, sh: f32) -> (Rect, Rect) {
    let bw = 220.0f32;
    let bh = 44.0f32;
    let gap = 24.0f32;
    let total = bw * 2.0 + gap;
    let x0 = (sw - total) / 2.0;
    let y = (sh * 0.70).clamp(360.0, (sh - 160.0).max(360.0));
    (
        Rect { x: x0, y, w: bw, h: bh },
        Rect { x: x0 + bw + gap, y, w: bw, h: bh },
    )
}

/// Rectángulo clicable del interruptor «Trucos: SÍ/NO» de la pantalla de
/// nombre de mundo nuevo (oculto en «Guardar como...»).
fn name_cheats_rect(sw: f32, sh: f32) -> Rect {
    let bw = 360.0f32;
    let bh = 38.0f32;
    let by = (sh * 0.32).clamp(180.0, (sh - 280.0).max(180.0)) + 56.0 + 88.0;
    Rect {
        x: (sw - bw) / 2.0,
        y: by,
        w: bw,
        h: bh,
    }
}

fn ensure_world_selection_visible(boot: &mut crate::Boot, sw: f32, sh: f32) {
    let n = boot.worlds.len();
    if n == 0 {
        boot.worlds_sel = 0;
        boot.worlds_scroll = 0;
        return;
    }
    if boot.worlds_sel >= n {
        boot.worlds_sel = n - 1;
    }
    let max_rows = worlds_max_rows(sh);
    let _ = sw;
    if boot.worlds_sel < boot.worlds_scroll {
        boot.worlds_scroll = boot.worlds_sel;
    }
    if boot.worlds_sel >= boot.worlds_scroll + max_rows {
        boot.worlds_scroll = boot.worlds_sel + 1 - max_rows;
    }
    let max_scroll = n.saturating_sub(max_rows);
    if boot.worlds_scroll > max_scroll {
        boot.worlds_scroll = max_scroll;
    }
}

/// Entrada de la pantalla [`Screen::Worlds`]: navegación W/S/flechas,
/// ratón (hover + clic) y Esc para volver.
pub fn handle_worlds_input(boot: &mut crate::Boot) -> MenuAction {
    let sw = screen_width();
    let sh = screen_height();
    let n = boot.worlds.len();
    let mut action = MenuAction::None;
    if is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::Backspace) {
        return MenuAction::BackFromWorlds;
    }
    if n > 0 {
        if is_key_pressed(KeyCode::W) || is_key_pressed(KeyCode::Up) {
            boot.worlds_sel = (boot.worlds_sel + n - 1) % n;
        }
        if is_key_pressed(KeyCode::S) || is_key_pressed(KeyCode::Down) {
            boot.worlds_sel = (boot.worlds_sel + 1) % n;
        }
        if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Space) {
            action = MenuAction::LoadSelectedWorld;
        }
        ensure_world_selection_visible(boot, sw, sh);
        let max_rows = worlds_max_rows(sh);
        let start = boot.worlds_scroll;
        let visible = n.saturating_sub(start).min(max_rows);
        let (mx, my) = mouse_position();
        for row in 0..visible {
            let idx = start + row;
            let r = world_row_rect(row, sw, sh);
            if mx >= r.x && mx <= r.x + r.w && my >= r.y && my <= r.y + r.h {
                boot.worlds_sel = idx;
                if is_mouse_button_pressed(MouseButton::Left) {
                    action = MenuAction::LoadSelectedWorld;
                }
            }
        }
    }
    if action != MenuAction::None {
        boot.audio.play_cue(crate::audio::AudioCue::MenuClick);
    }
    action
}

/// Entrada de la pantalla [`Screen::WorldName`]: edición de texto UTF-8
/// (máx. 32 caracteres), Ctrl+A para borrar, Enter/clic en el botón para
/// confirmar y Esc/Cancelar para volver.
pub fn handle_world_name_input(boot: &mut crate::Boot) -> MenuAction {
    let sw = screen_width();
    let sh = screen_height();
    let ctrl = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
    let cmd = is_key_down(KeyCode::LeftSuper) || is_key_down(KeyCode::RightSuper);
    let modifier = ctrl || cmd;
    if modifier && is_key_pressed(KeyCode::A) {
        boot.name_input.clear();
    }
    if is_key_pressed(KeyCode::Backspace) {
        boot.name_input.pop();
    }
    // Pegar con Ctrl+V / Cmd+V / Shift+Insert (multiplataforma vía miniquad).
    if let Some(pasted) = clipboard_paste_text() {
        let room = save::MAX_WORLD_NAME_CHARS.saturating_sub(boot.name_input.chars().count());
        let cleaned: String = pasted
            .chars()
            .filter(|&c| c != '\n' && c != '\r' && !c.is_control() && c != '"' && c != '\\')
            .take(room)
            .collect();
        boot.name_input.push_str(&cleaned);
    }
    if modifier {
        // Con Ctrl/Cmd pulsado no se escriben letras (p. ej. Ctrl+A borra).
        while get_char_pressed().is_some() {}
    } else {
        while let Some(c) = get_char_pressed() {
            if c == '\n' || c == '\r' {
                continue;
            }
            if !c.is_control() && c != '"' && c != '\\' {
                if boot.name_input.chars().count() < save::MAX_WORLD_NAME_CHARS {
                    boot.name_input.push(c);
                }
            }
        }
    }
    let mut action = MenuAction::None;
    if is_key_pressed(KeyCode::Enter) {
        action = MenuAction::ConfirmWorldName;
    }
    if is_key_pressed(KeyCode::Escape) {
        action = MenuAction::CancelWorldName;
    }
    let (ok_r, cancel_r) = name_button_rects(sw, sh);
    let cheats_r = name_cheats_rect(sw, sh);
    let editable_cheats = !boot.name_purpose.is_save_as();
    if editable_cheats && is_key_pressed(KeyCode::Tab) {
        boot.pending_cheats = !boot.pending_cheats;
        boot.audio.play_cue(crate::audio::AudioCue::MenuClick);
    }
    let (mx, my) = mouse_position();
    if is_mouse_button_pressed(MouseButton::Left) {
        if editable_cheats
            && mx >= cheats_r.x
            && mx <= cheats_r.x + cheats_r.w
            && my >= cheats_r.y
            && my <= cheats_r.y + cheats_r.h
        {
            boot.pending_cheats = !boot.pending_cheats;
            boot.audio.play_cue(crate::audio::AudioCue::MenuClick);
        } else if mx >= ok_r.x && mx <= ok_r.x + ok_r.w && my >= ok_r.y && my <= ok_r.y + ok_r.h {
            action = MenuAction::ConfirmWorldName;
        } else if mx >= cancel_r.x
            && mx <= cancel_r.x + cancel_r.w
            && my >= cancel_r.y
            && my <= cancel_r.y + cancel_r.h
        {
            action = MenuAction::CancelWorldName;
        }
    }
    if action != MenuAction::None {
        boot.audio.play_cue(crate::audio::AudioCue::MenuClick);
    }
    action
}

/// ¿La combinación de teclas actual corresponde a un atajo de pegado
/// habitual? Cubre Windows/Linux (Ctrl+V), macOS (Cmd+V) y X11/terminales
/// (Shift+Insert). Función pura testeable.
pub fn paste_shortcut_pressed(
    ctrl: bool,
    cmd: bool,
    shift: bool,
    v_pressed: bool,
    insert_pressed: bool,
) -> bool {
    (v_pressed && (ctrl || cmd)) || (insert_pressed && shift && !ctrl && !cmd)
}

/// Lee el portapapeles del sistema si se pulsó un atajo de pegado
/// (miniquad lo soporta en X11, Wayland, Windows, macOS y Android).
pub fn clipboard_paste_text() -> Option<String> {
    let ctrl = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
    let cmd = is_key_down(KeyCode::LeftSuper) || is_key_down(KeyCode::RightSuper);
    let shift = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
    if !paste_shortcut_pressed(
        ctrl,
        cmd,
        shift,
        is_key_pressed(KeyCode::V),
        is_key_pressed(KeyCode::Insert),
    ) {
        return None;
    }
    macroquad::miniquad::window::clipboard_get()
}

/// Filtra texto pegado/escrito para el campo de dirección IP:puerto
/// (admite letras/números de host, `.`, `:`, `-`, `_`, `[`, `]` y `%` de
/// IPv6; descarta espacios, saltos de línea y caracteres de control).
pub fn sanitize_address_field(raw: &str, max_chars: usize) -> String {
    raw.chars()
        .filter(|c| !c.is_control() && !c.is_whitespace())
        .filter(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '.' | ':' | '-' | '_' | '[' | ']' | '%')
        })
        .take(max_chars)
        .collect()
}

/// Filtra texto para el nombre de jugador (letras ASCII, números, `_` y
/// `-`; máximo `max_chars`). No sustituye vacío por «Jugador»: el campo
/// puede quedar vacío mientras se edita; se sanea al conectar.
pub fn sanitize_player_name_field(raw: &str, max_chars: usize) -> String {
    raw.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(max_chars)
        .collect()
}

/// Filtra la contraseña opcional del formulario Multijugador (ASCII
/// imprimible sin espacios, máx. `max_chars`).
pub fn sanitize_password_field(raw: &str, max_chars: usize) -> String {
    raw.chars()
        .filter(|c| c.is_ascii_graphic())
        .take(max_chars)
        .collect()
}

/// Rectángulos de los campos de la pantalla Multijugador:
/// [dirección, nombre, contraseña].
pub fn multiplayer_field_rects(sw: f32, _sh: f32) -> [Rect; 3] {
    let bw = (sw - 140.0).min(640.0).max(360.0);
    let bx = (sw - bw) / 2.0;
    [
        Rect { x: bx, y: 118.0, w: bw, h: 40.0 },
        Rect { x: bx, y: 176.0, w: bw, h: 40.0 },
        Rect { x: bx, y: 234.0, w: bw, h: 40.0 },
    ]
}

/// Rectángulos de los botones de la pantalla Multijugador:
/// [Conectar, Crear servidor y jugar, Reconectar, Copiar invitación, Cancelar].
pub fn multiplayer_button_rects(sw: f32, sh: f32) -> [Rect; 5] {
    let widths = [135.0f32, 215.0, 145.0, 165.0, 115.0];
    let gap = 8.0f32;
    let total: f32 = widths.iter().sum::<f32>() + gap * 4.0;
    let x0 = (sw - total) / 2.0;
    let y = (sh - 160.0).clamp(430.0, (sh - 86.0).max(430.0));
    let mut x = x0;
    let mut rects = [Rect { x: 0.0, y, w: 0.0, h: 40.0 }; 5];
    for i in 0..5 {
        rects[i] = Rect { x, y, w: widths[i], h: 40.0 };
        x += widths[i] + gap;
    }
    rects
}

struct MpEntry {
    address: String,
    name: String,
    motd: String,
    lan: bool,
}

fn mp_entries(boot: &crate::Boot) -> Vec<MpEntry> {
    let mut out: Vec<MpEntry> = Vec::new();
    for s in boot.mp_saved.iter().take(4) {
        if out.iter().any(|e| e.address == s.address) {
            continue;
        }
        out.push(MpEntry {
            address: s.address.clone(),
            name: s.name.clone(),
            motd: s.motd.clone(),
            lan: false,
        });
    }
    if let Some(lan) = &boot.mp_lan {
        for s in lan.servers().into_iter().take(4) {
            if out.iter().any(|e| e.address == s.address) {
                continue;
            }
            out.push(MpEntry {
                address: s.address,
                name: String::new(),
                motd: s.motd,
                lan: true,
            });
        }
    }
    out
}

fn mp_row_limit(sw: f32, sh: f32) -> usize {
    let buttons = multiplayer_button_rects(sw, sh);
    let bottom = buttons[0].y - 92.0;
    if bottom <= 346.0 {
        0
    } else {
        (((bottom - 346.0) / 25.0).floor() as usize).min(5)
    }
}

fn mp_row_rects(sw: f32, sh: f32) -> Vec<Rect> {
    let n = mp_row_limit(sw, sh);
    let bw = (sw - 100.0).min(820.0).max(360.0);
    let bx = (sw - bw) / 2.0;
    (0..n)
        .map(|i| Rect { x: bx, y: 346.0 + i as f32 * 25.0, w: bw, h: 23.0 })
        .collect()
}

/// Entrada de la pantalla [`Screen::Multiplayer`]: edición de los campos
/// de dirección, nombre y contraseña; Tab/clic cambia el foco; pegado
/// multiplataforma; lista de servidores guardados y LAN con ping; botones
/// Conectar / Crear servidor y jugar / Copiar invitación / Cancelar.
pub fn handle_multiplayer_input(boot: &mut crate::Boot) -> MenuAction {
    // Escáner LAN y pings periódicos (no bloquean el render).
    if boot.mp_lan.is_none() {
        boot.mp_lan = Some(crate::net::LanScanner::start());
    }
    boot.mp_ping_timer -= get_frame_time().clamp(0.0, 0.1);
    if boot.mp_ping_timer <= 0.0 {
        boot.mp_ping_timer = 2.0;
        let mut targets: Vec<String> = Vec::new();
        for s in boot.mp_saved.iter().take(6) {
            targets.push(s.address.clone());
        }
        if let Some(lan) = &boot.mp_lan {
            for s in lan.servers() {
                targets.push(s.address);
            }
        }
        let raw = boot.mp_address.trim();
        let invite_addr = crate::net::parse_invite(raw).unwrap_or_else(|| raw.to_string());
        if let Ok(addr) = crate::net::normalize_address(&invite_addr) {
            targets.push(addr);
        }
        boot.mp_ping.refresh(&targets);
    }
    let ctrl = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
    let cmd = is_key_down(KeyCode::LeftSuper) || is_key_down(KeyCode::RightSuper);
    let modifier = ctrl || cmd;
    let focus = boot.mp_focus.min(2);
    if modifier && is_key_pressed(KeyCode::A) {
        match focus {
            0 => boot.mp_address.clear(),
            1 => boot.player_name.clear(),
            _ => boot.mp_password.clear(),
        }
    }
    if is_key_pressed(KeyCode::Backspace) {
        match focus {
            0 => { boot.mp_address.pop(); }
            1 => { boot.player_name.pop(); }
            _ => { boot.mp_password.pop(); }
        }
    }
    if is_key_pressed(KeyCode::Tab) {
        boot.mp_focus = (focus + 1) % 3;
    }
    if is_key_pressed(KeyCode::Down) {
        boot.mp_focus = (focus + 1) % 3;
    }
    if is_key_pressed(KeyCode::Up) {
        boot.mp_focus = (focus + 2) % 3;
    }
    // Pegar: Ctrl/Cmd+V o Shift+Insert. En dirección admite invitaciones
    // `minerust://IP:puerto`; en nombre y contraseña reemplaza el campo.
    if let Some(pasted) = clipboard_paste_text() {
        match focus {
            0 => {
                let raw = crate::net::parse_invite(&pasted).unwrap_or(pasted);
                let cleaned = sanitize_address_field(&raw, 64);
                if !cleaned.is_empty() {
                    boot.mp_address = cleaned;
                }
            }
            1 => {
                let cleaned = sanitize_player_name_field(&pasted, crate::net::MAX_NAME_LEN);
                if !cleaned.is_empty() {
                    boot.player_name = cleaned;
                }
            }
            _ => {
                let cleaned = sanitize_password_field(&pasted, crate::net::MAX_PASSWORD_LEN);
                if !cleaned.is_empty() {
                    boot.mp_password = cleaned;
                }
            }
        }
    }
    if modifier {
        while get_char_pressed().is_some() {}
    } else {
        while let Some(c) = get_char_pressed() {
            if c.is_control() {
                continue;
            }
            let mut tmp = String::new();
            tmp.push(c);
            match boot.mp_focus.min(2) {
                0 => {
                    let cleaned = sanitize_address_field(&tmp, 1);
                    if !cleaned.is_empty() && boot.mp_address.chars().count() < 64 {
                        boot.mp_address.push_str(&cleaned);
                    }
                }
                1 => {
                    let cleaned = sanitize_player_name_field(&tmp, 1);
                    if !cleaned.is_empty()
                        && boot.player_name.chars().count() < crate::net::MAX_NAME_LEN
                    {
                        boot.player_name.push_str(&cleaned);
                    }
                }
                _ => {
                    let cleaned = sanitize_password_field(&tmp, 1);
                    if !cleaned.is_empty()
                        && boot.mp_password.chars().count() < crate::net::MAX_PASSWORD_LEN
                    {
                        boot.mp_password.push_str(&cleaned);
                    }
                }
            }
        }
    }
    let mut action = MenuAction::None;
    if is_key_pressed(KeyCode::Enter) {
        action = MenuAction::ConnectServer;
    }
    if is_key_pressed(KeyCode::Escape) {
        action = MenuAction::BackFromMultiplayer;
    }
    let (mx, my) = mouse_position();
    if is_mouse_button_pressed(MouseButton::Left) {
        let sw = screen_width();
        let sh = screen_height();
        let fields = multiplayer_field_rects(sw, sh);
        for (i, r) in fields.iter().enumerate() {
            if mx >= r.x && mx <= r.x + r.w && my >= r.y && my <= r.y + r.h {
                boot.mp_focus = i as u8;
            }
        }
        let entries = mp_entries(boot);
        let rows = mp_row_rects(sw, sh);
        for (i, r) in rows.iter().enumerate() {
            if mx >= r.x && mx <= r.x + r.w && my >= r.y && my <= r.y + r.h {
                if let Some(e) = entries.get(i) {
                    boot.mp_address = e.address.clone();
                    if !e.name.is_empty() {
                        boot.player_name = e.name.clone();
                    }
                    boot.mp_focus = 0;
                    boot.mp_status = format!("Servidor seleccionado: {}", e.address);
                    boot.mp_ping_timer = 0.0;
                }
            }
        }
        let rects = multiplayer_button_rects(sw, sh);
        let actions = [
            MenuAction::ConnectServer,
            MenuAction::HostLocalServer,
            MenuAction::ReconnectServer,
            MenuAction::CopyInvite,
            MenuAction::BackFromMultiplayer,
        ];
        for i in 0..5 {
            let r = rects[i];
            if mx >= r.x && mx <= r.x + r.w && my >= r.y && my <= r.y + r.h {
                action = actions[i];
            }
        }
    }
    if action != MenuAction::None {
        boot.audio.play_cue(crate::audio::AudioCue::MenuClick);
    }
    action
}

/// Dibuja la pantalla Multijugador: campos de dirección/nombre/contraseña,
/// servidores guardados/LAN con ping y versión, estado y botones. Muestra
/// siempre la versión del cliente y la del servidor para que un desajuste
/// sea evidente antes y después de conectar.
fn draw_multiplayer_screen(boot: &crate::Boot) {
    let sw = screen_width();
    let sh = screen_height();
    draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.04, 0.05, 0.08, 1.0));
    let title = "Multijugador";
    let tw = measure_text(title, None, 40, 1.0).width;
    draw_text(title, (sw - tw) / 2.0, 40.0, 40.0, WHITE);
    let sub = "Conéctate por IP:puerto o pega una invitación minerust:// · también puedes crear un servidor local";
    let swd = measure_text(sub, None, 16, 1.0).width;
    draw_text(sub, (sw - swd) / 2.0, 62.0, 16.0, Color::new(0.88, 0.91, 0.96, 1.0));

    let [addr_r, name_r, pass_r] = multiplayer_field_rects(sw, sh);
    let bx = addr_r.x;
    let bw = addr_r.w;
    let label_col = Color::new(0.88, 0.92, 0.98, 1.0);
    let hint_col = Color::new(0.78, 0.86, 0.95, 1.0);
    let focus = boot.mp_focus.min(2);

    // --- Comprobación visible de versión cliente/servidor ---
    let client_ver = save::GAME_VERSION;
    let client_proto = crate::net::PROTOCOL_VERSION;
    let connected_ver = if boot.net.is_connected() && !boot.mp_server_version.is_empty() {
        Some((boot.mp_server_version.clone(), boot.mp_server_protocol))
    } else {
        None
    };
    let raw = boot.mp_address.trim();
    let invite_addr = crate::net::parse_invite(raw).unwrap_or_else(|| raw.to_string());
    let norm_addr = crate::net::normalize_address(&invite_addr).unwrap_or(invite_addr);
    let ping_now = boot.mp_ping.get(&norm_addr).or_else(|| boot.mp_ping.get(raw));
    let server_info: Option<(String, u16)> = if let Some((v, p)) = connected_ver {
        Some((v, p))
    } else {
        match &ping_now {
            Some(Ok(st)) => Some((st.version.clone(), st.protocol)),
            _ => None,
        }
    };
    let ping_failed = ping_now.as_ref().map_or(false, |r| r.is_err());
    let versions_ok = server_info.as_ref().map_or(false, |(sv, sp)| {
        crate::net::versions_compatible(client_ver, sv) && *sp == client_proto
    });
    let version_mismatch = server_info
        .as_ref()
        .map_or(false, |(sv, sp)| {
            !crate::net::versions_compatible(client_ver, sv) || *sp != client_proto
        });
    let banner = if let Some((sv, sp)) = &server_info {
        if versions_ok {
            format!(
                "VERSIONES OK  ·  CLIENTE: MineRust v{} (protocolo v{})  =  SERVIDOR: MineRust v{} (protocolo v{})",
                client_ver, client_proto, sv, sp
            )
        } else {
            format!(
                "ERROR DE VERSIÓN: CLIENTE MineRust v{} (protocolo v{}) != SERVIDOR MineRust v{} (protocolo v{}) — actualiza ambos lados",
                client_ver, client_proto, sv, sp
            )
        }
    } else if ping_failed {
        format!(
            "CLIENTE: MineRust v{} (protocolo v{})  ·  SERVIDOR: sin respuesta al comprobar la versión",
            client_ver, client_proto
        )
    } else {
        format!(
            "CLIENTE: MineRust v{} (protocolo v{})  ·  SERVIDOR: escribe la dirección y pulsa Conectar para comprobar su versión",
            client_ver, client_proto
        )
    };
    let (banner_bg, banner_border, banner_col) = if version_mismatch {
        (
            Color::new(0.34, 0.06, 0.06, 1.0),
            Color::new(1.0, 0.42, 0.36, 1.0),
            Color::new(1.0, 0.86, 0.82, 1.0),
        )
    } else if versions_ok {
        (
            Color::new(0.06, 0.20, 0.10, 1.0),
            Color::new(0.48, 0.92, 0.58, 1.0),
            Color::new(0.84, 1.0, 0.88, 1.0),
        )
    } else {
        (
            Color::new(0.08, 0.12, 0.18, 1.0),
            Color::new(0.48, 0.70, 0.92, 1.0),
            Color::new(0.86, 0.93, 1.0, 1.0),
        )
    };
    let banner_w = (sw - 40.0).min(1080.0);
    let banner_x = (sw - banner_w) / 2.0;
    let banner_y = 72.0;
    let banner_h = 28.0;
    draw_rectangle(banner_x, banner_y, banner_w, banner_h, banner_bg);
    draw_rectangle_lines(
        banner_x,
        banner_y,
        banner_w,
        banner_h,
        if version_mismatch { 2.5 } else { 1.5 },
        banner_border,
    );
    let b_size = if banner_w < 900.0 { 14 } else { 16 };
    let shown_banner = if measure_text(&banner, None, b_size, 1.0).width > banner_w - 16.0 {
        // Recorta con puntos suspensivos si la ventana es muy estrecha.
        let mut t = banner.clone();
        while t.chars().count() > 8
            && measure_text(&format!("{}...", t), None, b_size, 1.0).width > banner_w - 16.0
        {
            t.pop();
        }
        format!("{}...", t)
    } else {
        banner
    };
    let bbw = measure_text(&shown_banner, None, b_size, 1.0).width;
    draw_text(
        &shown_banner,
        (sw - bbw) / 2.0,
        banner_y + 19.0,
        b_size as f32,
        banner_col,
    );

    let draw_field = |r: Rect,
                      focused: bool,
                      text: &str,
                      placeholder: &str,
                      font_size: u16| {
        let bg = if focused {
            Color::new(0.13, 0.17, 0.24, 1.0)
        } else {
            Color::new(0.10, 0.12, 0.16, 1.0)
        };
        draw_rectangle(r.x, r.y, r.w, r.h, bg);
        let border = if focused {
            Color::new(0.55, 0.88, 1.0, 1.0)
        } else {
            Color::new(0.60, 0.66, 0.76, 1.0)
        };
        draw_rectangle_lines(r.x, r.y, r.w, r.h, if focused { 2.5 } else { 1.5 }, border);
        let (shown, col) = if text.is_empty() {
            if focused {
                ("|".to_string(), WHITE)
            } else {
                (placeholder.to_string(), Color::new(0.68, 0.73, 0.80, 1.0))
            }
        } else if focused {
            (format!("{}|", text), WHITE)
        } else {
            (text.to_string(), Color::new(0.96, 0.97, 1.0, 1.0))
        };
        draw_text(
            &shown,
            r.x + 12.0,
            r.y + r.h / 2.0 + font_size as f32 * 0.35,
            font_size as f32,
            col,
        );
    };

    draw_text(
        "Servidor (IP:puerto) o invitación minerust://",
        bx,
        addr_r.y - 7.0,
        16.0,
        label_col,
    );
    let paste_hint = "Ctrl+V / Cmd+V / Shift+Insert: pegar";
    let phw = measure_text(paste_hint, None, 14, 1.0).width;
    draw_text(
        paste_hint,
        bx + bw - phw,
        addr_r.y - 7.0,
        14.0,
        hint_col,
    );
    draw_field(addr_r, focus == 0, &boot.mp_address, "127.0.0.1:25565", 22);
    draw_text(
        "Tu nombre de jugador (cuenta e inventario persistentes por nombre)",
        name_r.x,
        name_r.y - 7.0,
        16.0,
        label_col,
    );
    let count_txt = format!(
        "{}/{}",
        boot.player_name.chars().count(),
        crate::net::MAX_NAME_LEN
    );
    let ctw = measure_text(&count_txt, None, 14, 1.0).width;
    draw_text(
        &count_txt,
        name_r.x + name_r.w - ctw,
        name_r.y - 7.0,
        14.0,
        hint_col,
    );
    draw_field(name_r, focus == 1, &boot.player_name, "Jugador", 22);
    draw_text(
        "Contraseña de la cuenta (opcional; se guarda un token de dispositivo)",
        pass_r.x,
        pass_r.y - 7.0,
        16.0,
        label_col,
    );
    let masked = "*".repeat(boot.mp_password.chars().count());
    draw_field(
        pass_r,
        focus == 2,
        &masked,
        "Opcional · solo si tu nombre ya está registrado",
        21,
    );
    let info = "El servidor guarda tu posición, vida, inventario y armadura por cuenta; si mueres sueltas tus objetos.";
    let iw = measure_text(info, None, 15, 1.0).width;
    draw_text(
        info,
        (sw - iw) / 2.0,
        pass_r.y + pass_r.h + 19.0,
        15.0,
        Color::new(0.82, 0.87, 0.94, 1.0),
    );

    // Lista de servidores guardados y descubiertos por LAN.
    let entries = mp_entries(boot);
    let rows = mp_row_rects(sw, sh);
    draw_text(
        "Servidores guardados / LAN (clic para usar) · versión del servidor comprobada",
        bx,
        322.0,
        15.0,
        Color::new(0.78, 0.85, 0.94, 1.0),
    );
    let (mx, my) = mouse_position();
    if entries.is_empty() {
        draw_text(
            "Aún no hay servidores guardados; escribe una IP o crea uno local.",
            bx,
            346.0,
            15.0,
            Color::new(0.76, 0.80, 0.88, 1.0),
        );
    }
    for (i, r) in rows.iter().enumerate() {
        let Some(e) = entries.get(i) else { break };
        let hovered = mx >= r.x && mx <= r.x + r.w && my >= r.y && my <= r.y + r.h;
        let ping_res = boot.mp_ping.get(&e.address);
        let row_mismatch = match &ping_res {
            Some(Ok(st)) => {
                !crate::net::versions_compatible(client_ver, &st.version)
                    || st.protocol != client_proto
            }
            _ => false,
        };
        let bg = if row_mismatch {
            if hovered {
                Color::new(0.32, 0.10, 0.10, 1.0)
            } else {
                Color::new(0.20, 0.07, 0.07, 1.0)
            }
        } else if hovered {
            Color::new(0.20, 0.27, 0.37, 1.0)
        } else {
            Color::new(0.10, 0.12, 0.17, 1.0)
        };
        draw_rectangle(r.x, r.y, r.w, r.h, bg);
        if row_mismatch {
            draw_rectangle_lines(r.x, r.y, r.w, r.h, 1.5, Color::new(1.0, 0.45, 0.4, 1.0));
        }
        let tag = if e.lan { "LAN" } else { "Guardado" };
        let nm = if e.name.is_empty() { "-" } else { e.name.as_str() };
        let motd: String = e.motd.chars().take(18).collect();
        let left = format!("[{}] {}  ·  {}  ·  {}", tag, e.address, nm, motd);
        draw_text(&left, r.x + 8.0, r.y + 17.0, 16.0, Color::new(0.95, 0.97, 1.0, 1.0));
        let (ping, ping_col) = match &ping_res {
            Some(Ok(st)) => {
                let ok = crate::net::versions_compatible(client_ver, &st.version)
                    && st.protocol == client_proto;
                if ok {
                    (
                        format!(
                            "v{} OK · {}/{} · {} ms",
                            st.version, st.players, st.max_players, st.latency_ms
                        ),
                        Color::new(0.68, 0.98, 0.74, 1.0),
                    )
                } else {
                    (
                        format!(
                            "ERROR: servidor v{} (protocolo v{}) != cliente v{}",
                            st.version, st.protocol, client_ver
                        ),
                        Color::new(1.0, 0.72, 0.66, 1.0),
                    )
                }
            }
            Some(Err(_)) => (
                "ERROR: sin respuesta".to_string(),
                Color::new(1.0, 0.72, 0.66, 1.0),
            ),
            None => (
                "comprobando…".to_string(),
                Color::new(0.72, 0.80, 0.90, 1.0),
            ),
        };
        let pw = measure_text(&ping, None, 14, 1.0).width;
        draw_text(&ping, r.x + r.w - pw - 8.0, r.y + 17.0, 14.0, ping_col);
    }

    let rects = multiplayer_button_rects(sw, sh);
    if !boot.mp_status.is_empty() {
        let lines = wrap_text(&boot.mp_status, (sw - 120.0).min(1040.0), 18);
        let err = boot.mp_status.starts_with("Error")
            || boot.mp_status.starts_with("No se pudo")
            || boot.mp_status.contains("ERROR DE VERSIÓN")
            || boot.mp_status.contains("versión incompatible");
        let col = if err {
            Color::new(1.0, 0.82, 0.78, 1.0)
        } else {
            Color::new(0.74, 1.0, 0.80, 1.0)
        };
        let shown: Vec<String> = lines.into_iter().take(3).collect();
        let box_w = shown
            .iter()
            .map(|l| measure_text(l, None, 18, 1.0).width)
            .fold(0.0f32, f32::max)
            .max(300.0)
            + 28.0;
        let box_h = shown.len() as f32 * 22.0 + 12.0;
        let by = (rects[0].y - box_h - 10.0).max(456.0);
        let bxx = (sw - box_w.min(sw - 24.0)) / 2.0;
        draw_rectangle(
            bxx,
            by,
            box_w.min(sw - 24.0),
            box_h,
            if err {
                Color::new(0.22, 0.04, 0.04, 0.96)
            } else {
                Color::new(0.04, 0.13, 0.09, 0.96)
            },
        );
        draw_rectangle_lines(
            bxx,
            by,
            box_w.min(sw - 24.0),
            box_h,
            if err { 2.0 } else { 1.5 },
            if err {
                Color::new(1.0, 0.42, 0.36, 1.0)
            } else {
                Color::new(0.45, 0.88, 0.58, 1.0)
            },
        );
        let mut y = by + 22.0;
        for line in &shown {
            let lw = measure_text(line, None, 18, 1.0).width;
            draw_text(line, (sw - lw) / 2.0, y, 18.0, col);
            y += 22.0;
        }
    }
    let labels = [
        "Conectar",
        "Crear servidor y jugar",
        "Reconectar",
        "Copiar invitación",
        "Cancelar",
    ];
    for i in 0..5 {
        let r = rects[i];
        let hovered = mx >= r.x && mx <= r.x + r.w && my >= r.y && my <= r.y + r.h;
        let bg = if hovered {
            Color::new(0.32, 0.42, 0.54, 1.0)
        } else {
            Color::new(0.17, 0.20, 0.27, 1.0)
        };
        draw_rectangle(r.x, r.y, r.w, r.h, bg);
        draw_rectangle_lines(
            r.x,
            r.y,
            r.w,
            r.h,
            2.0,
            if hovered { WHITE } else { Color::new(0.65, 0.72, 0.82, 1.0) },
        );
        let lw = measure_text(labels[i], None, 18, 1.0).width;
        draw_text(
            labels[i],
            r.x + (r.w - lw) / 2.0,
            r.y + r.h / 2.0 + 6.0,
            18.0,
            if hovered { WHITE } else { Color::new(0.94, 0.96, 0.99, 1.0) },
        );
    }
    let diag = "Si no conecta: revisa IP/puerto, firewall y reenvío TCP del router, o usa una VPN LAN (ZeroTier/Tailscale).";
    let dw = measure_text(diag, None, 14, 1.0).width;
    draw_text(
        diag,
        (sw - dw) / 2.0,
        sh - 44.0,
        14.0,
        Color::new(0.74, 0.81, 0.90, 1.0),
    );
    let hint = menu_hint(Screen::Multiplayer);
    let hw = measure_text(hint, None, 16, 1.0).width;
    draw_text(
        hint,
        (sw - hw) / 2.0,
        sh - 20.0,
        16.0,
        Color::new(0.92, 0.95, 1.0, 0.95),
    );
}

/// Dibuja la lista de mundos guardados: cada fila muestra el nombre y
/// la versión del juego grabada (o «sin versión registrada» en legacy).
fn draw_worlds_screen(boot: &crate::Boot) {
    let sw = screen_width();
    let sh = screen_height();
    draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.04, 0.05, 0.08, 1.0));
    let title = "Mundos guardados";
    let tw = measure_text(title, None, 46, 1.0).width;
    draw_text(title, (sw - tw) / 2.0, 62.0, 46.0, WHITE);
    let sub = format!(
        "Versión actual del juego: v{}  ·  {} mundo(s) guardado(s)",
        save::GAME_VERSION,
        boot.worlds.len()
    );
    let swd = measure_text(&sub, None, 20, 1.0).width;
    draw_text(&sub, (sw - swd) / 2.0, 94.0, 20.0, Color::new(0.92, 0.94, 0.98, 1.0));

    if boot.worlds.is_empty() {
        let l1 = "No hay mundos guardados todavía.";
        let l2 = "Crea uno con «Jugar» y guárdalo desde la pausa con «Guardar como...».";
        let w1 = measure_text(l1, None, 24, 1.0).width;
        let w2 = measure_text(l2, None, 20, 1.0).width;
        draw_text(l1, (sw - w1) / 2.0, sh * 0.40, 26.0, Color::new(0.96, 0.97, 1.0, 1.0));
        draw_text(l2, (sw - w2) / 2.0, sh * 0.40 + 38.0, 20.0, Color::new(0.84, 0.88, 0.95, 1.0));
    } else {
        let n = boot.worlds.len();
        let max_rows = worlds_max_rows(sh);
        let start = boot.worlds_scroll.min(n.saturating_sub(max_rows));
        let visible = n.saturating_sub(start).min(max_rows);
        let (mx, my) = mouse_position();
        for row in 0..visible {
            let idx = start + row;
            let info = &boot.worlds[idx];
            let r = world_row_rect(row, sw, sh);
            let hovered = mx >= r.x && mx <= r.x + r.w && my >= r.y && my <= r.y + r.h;
            let selected = idx == boot.worlds_sel;
            let bg = if selected {
                Color::new(0.20, 0.27, 0.36, 1.0)
            } else if hovered {
                Color::new(0.15, 0.17, 0.22, 1.0)
            } else {
                Color::new(0.10, 0.11, 0.14, 1.0)
            };
            draw_rectangle(r.x, r.y, r.w, r.h, bg);
            if selected {
                draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0, WHITE);
            } else {
                draw_rectangle_lines(r.x, r.y, r.w, r.h, 1.0, Color::new(0.28, 0.30, 0.36, 1.0));
            }
            let name_col = if info.hardcore {
                Color::new(0.95, 0.35, 0.35, 1.0)
            } else {
                WHITE
            };
            draw_text(&info.name, r.x + 16.0, r.y + 23.0, 22.0, name_col);
            let detail_col = if info.error.is_some() {
                Color::new(1.0, 0.58, 0.52, 1.0)
            } else {
                Color::new(0.88, 0.91, 0.97, 1.0)
            };
            draw_text(&info.details_label(), r.x + 16.0, r.y + 45.0, 17.0, detail_col);
            // Ruta del archivo a la derecha.
            let path_short = info.path.rsplit('/').next().unwrap_or(&info.path);
            let pw = measure_text(path_short, None, 14, 1.0).width;
            if pw < r.w * 0.32 {
                draw_text(
                    path_short,
                    r.x + r.w - pw - 12.0,
                    r.y + 18.0,
                    14.0,
                    Color::new(0.74, 0.78, 0.86, 1.0),
                );
            }
        }
        if n > max_rows {
            let info = format!(
                "Mostrando {}-{} de {} · W/S para desplazar",
                start + 1,
                start + visible,
                n
            );
            let iw = measure_text(&info, None, 16, 1.0).width;
            draw_text(&info, (sw - iw) / 2.0, 130.0 + max_rows as f32 * 60.0 + 2.0, 16.0,
                Color::new(0.82, 0.86, 0.94, 1.0));
        }
    }

    if let Some(msg) = &boot.menu_error {
        let lines = wrap_text(msg, 900.0, 18);
        let col = Color::new(1.0, 0.84, 0.80, 1.0);
        let box_h = lines.len() as f32 * 23.0 + 14.0;
        let y0 = sh - 112.0 - (lines.len().saturating_sub(1) as f32) * 23.0;
        draw_rectangle(sw * 0.5 - 470.0, y0 - 20.0, 940.0, box_h, Color::new(0.24, 0.04, 0.04, 0.95));
        draw_rectangle_lines(sw * 0.5 - 470.0, y0 - 20.0, 940.0, box_h, 2.0, Color::new(1.0, 0.42, 0.36, 1.0));
        let mut y = y0;
        for line in lines {
            let lw = measure_text(&line, None, 18, 1.0).width;
            draw_text(&line, (sw - lw) / 2.0, y, 18.0, col);
            y += 23.0;
        }
    }
    let hint = menu_hint(Screen::Worlds);
    let hw = measure_text(hint, None, 16, 1.0).width;
    draw_text(hint, (sw - hw) / 2.0, sh - 22.0, 16.0, Color::new(0.94, 0.96, 1.0, 0.95));
}

/// Dibuja la pantalla de entrada de nombre de mundo (nuevo mundo o
/// «Guardar como...»), con la versión que quedará marcada en el archivo.
fn draw_world_name_screen(boot: &crate::Boot) {
    let sw = screen_width();
    let sh = screen_height();
    draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.04, 0.05, 0.08, 1.0));
    let purpose = boot.name_purpose;
    let title = purpose.title();
    let tw = measure_text(title, None, 46, 1.0).width;
    let title_col = if purpose == NamePurpose::NewHardcore {
        Color::new(0.95, 0.35, 0.35, 1.0)
    } else {
        WHITE
    };
    draw_text(title, (sw - tw) / 2.0, 74.0, 46.0, title_col);
    let sub = match purpose {
        NamePurpose::NewHardcore => "Escribe un nombre para el mundo hardcore (sin respawn)",
        NamePurpose::SaveAs => "Escribe el nombre con el que quieres guardar este mundo",
        _ => "Escribe un nombre para el mundo (máx. 32 caracteres)",
    };
    let swd = measure_text(sub, None, 20, 1.0).width;
    draw_text(sub, (sw - swd) / 2.0, 110.0, 20.0, Color::new(0.92, 0.94, 0.98, 1.0));

    let bw = (sw - 140.0).min(620.0).max(360.0);
    let bx = (sw - bw) / 2.0;
    let by = (sh * 0.32).clamp(180.0, (sh - 280.0).max(180.0));
    let bh = 56.0;
    draw_rectangle(bx, by, bw, bh, Color::new(0.09, 0.10, 0.13, 1.0));
    draw_rectangle_lines(bx, by, bw, bh, 2.0, Color::new(0.75, 0.82, 0.95, 1.0));
    let (shown, col) = if boot.name_input.is_empty() {
        ("Escribe un nombre...".to_string(), Color::new(0.74, 0.78, 0.86, 1.0))
    } else {
        (format!("{}|", boot.name_input), WHITE)
    };
    draw_text(&shown, bx + 16.0, by + 37.0, 25.0, col);
    let count = format!("{}/{}", boot.name_input.chars().count(), save::MAX_WORLD_NAME_CHARS);
    let cw = measure_text(&count, None, 16, 1.0).width;
    draw_text(&count, bx + bw - cw - 10.0, by + bh + 22.0, 16.0, Color::new(0.82, 0.86, 0.93, 1.0));

    // Vista previa del archivo y versión que se marcará.
    let preview_name = save::sanitize_world_name(&boot.name_input);
    let preview_path = save::named_save_path(&preview_name);
    let preview = format!(
        "Archivo: {}  ·  Versión del juego: v{}",
        preview_path,
        save::GAME_VERSION
    );
    let pw = measure_text(&preview, None, 17, 1.0).width;
    draw_text(&preview, (sw - pw) / 2.0, by + bh + 52.0, 17.0,
        Color::new(0.88, 0.92, 0.98, 1.0));

    if !purpose.is_save_as() {
        let r = name_cheats_rect(sw, sh);
        let on = boot.pending_cheats;
        let (mx, my) = mouse_position();
        let hovered = mx >= r.x && mx <= r.x + r.w && my >= r.y && my <= r.y + r.h;
        let bg = if on {
            Color::new(0.10, 0.28, 0.18, 0.98)
        } else {
            Color::new(0.16, 0.17, 0.22, 0.98)
        };
        let border = if hovered {
            WHITE
        } else if on {
            Color::new(0.45, 0.95, 0.62, 0.95)
        } else {
            Color::new(0.55, 0.60, 0.70, 0.9)
        };
        draw_rectangle(r.x, r.y, r.w, r.h, bg);
        draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0, border);
        let label = format!("Trucos: {} (clic o Tab)", if on { "SÍ" } else { "NO" });
        let lw = measure_text(&label, None, 21, 1.0).width;
        draw_text(
            &label,
            r.x + (r.w - lw) / 2.0,
            r.y + r.h / 2.0 + 7.0,
            21.0,
            if on { Color::new(0.82, 1.0, 0.88, 1.0) } else { Color::new(0.95, 0.97, 1.0, 1.0) },
        );
    }

    if let Some(msg) = &boot.menu_error {
        let lines = wrap_text(msg, bw.max(420.0), 18);
        let col = Color::new(1.0, 0.84, 0.80, 1.0);
        let mut y = by + bh + 146.0;
        for line in lines {
            let lw = measure_text(&line, None, 18, 1.0).width;
            draw_text(&line, (sw - lw) / 2.0, y, 18.0, col);
            y += 23.0;
        }
    }

    let (ok_r, cancel_r) = name_button_rects(sw, sh);
    let (mx, my) = mouse_position();
    for (r, label) in [
        (ok_r, purpose.confirm_label()),
        (cancel_r, "Cancelar"),
    ] {
        let hovered = mx >= r.x && mx <= r.x + r.w && my >= r.y && my <= r.y + r.h;
        let bg = if hovered {
            Color::new(0.30, 0.38, 0.48, 1.0)
        } else {
            Color::new(0.15, 0.17, 0.22, 1.0)
        };
        draw_rectangle(r.x, r.y, r.w, r.h, bg);
        draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0, if hovered { WHITE } else { Color::new(0.5, 0.55, 0.62, 1.0) });
        let lw = measure_text(label, None, 22, 1.0).width;
        draw_text(label, r.x + (r.w - lw) / 2.0, r.y + r.h / 2.0 + 7.0, 22.0,
            if hovered { WHITE } else { Color::new(0.95, 0.97, 1.0, 1.0) });
    }
    let hint = menu_hint(Screen::WorldName);
    let hw = measure_text(hint, None, 16, 1.0).width;
    draw_text(hint, (sw - hw) / 2.0, sh - 22.0, 16.0, Color::new(0.94, 0.96, 1.0, 0.95));
}

/// Dibuja la pantalla de menú correspondiente (encima del mundo ya dibujado).
/// El menú principal cubre todo con fondo opaco; pausa/opciones oscurecen la
/// vista del juego.
pub fn draw_menu(boot: &crate::Boot) {
    let sw = screen_width();
    let sh = screen_height();
    if boot.screen == Screen::Worlds {
        draw_worlds_screen(boot);
        return;
    }
    if boot.screen == Screen::WorldName {
        draw_world_name_screen(boot);
        return;
    }
    if boot.screen == Screen::Multiplayer {
        draw_multiplayer_screen(boot);
        return;
    }
    let buttons = buttons_for_network(
        boot.screen,
        save::save_exists(&boot.save_path),
        boot.net.is_connected(),
    );

    match boot.screen {
        Screen::MainMenu => {
            draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.04, 0.05, 0.08, 1.0));
        }
        Screen::Paused | Screen::Options | Screen::ConfirmOverwrite => {
            draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.0, 0.0, 0.0, 0.62));
        }
        // Fase 17A (wiki Hardcore): el fin de juego oscurece MÁS que la
        // pausa (el mundo muerto queda apenas tras un telón negro).
        Screen::GameOver => {
            draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.0, 0.0, 0.0, 0.78));
        }
        // El inventario (Fase 4), la mesa de trabajo (Fase 5), el horno
        // (Fase 7), el cofre (Fase 12C), la mesa de encantamiento (Fase
        // 15A), la mesa de brewing (Fase 15B) y los créditos del End
        // (Fase 14C) se dibujan desde main.rs con su propia UI. Fase
        // 17D: el árbol de logros desde achievements::draw_tree.
        Screen::Playing
        | Screen::Inventory
        | Screen::CraftingTable
        | Screen::Furnace
        | Screen::Chest
        | Screen::EnchantingTable
        | Screen::BrewingStand
        | Screen::Credits
        | Screen::Achievements
        | Screen::Worlds
        | Screen::WorldName
        | Screen::Multiplayer => return,
    }

    // Título.
    let title = match boot.screen {
        Screen::MainMenu => "Minecraft básico",
        Screen::Paused => "Menú de pausa",
        Screen::Options => "Opciones",
        // Corrección A1: confirmación antes de pisar la partida guardada.
        Screen::ConfirmOverwrite => "Sobrescribir la partida",
        // Fase 17A (wiki Hardcore): fin de juego — texto ORIGINAL.
        Screen::GameOver => "¡Has muerto!",
        Screen::Playing
        | Screen::Inventory
        | Screen::CraftingTable
        | Screen::Furnace
        | Screen::Chest
        | Screen::EnchantingTable
        | Screen::BrewingStand
        | Screen::Credits
        | Screen::Achievements
        | Screen::Worlds
        | Screen::WorldName
        | Screen::Multiplayer => return,
    };
    // Corrección B3: título y subtítulo se colocan POR ENCIMA del primer
    // botón real (antes el título lo pisaba con 5 botones y el subtítulo
    // de valores quedaba oculto debajo del primer botón).
    let n = buttons.len();
    let first_y = if n > 0 {
        button_rect(0, n, sw, sh).y
    } else {
        sh / 2.0
    };
    let has_sub = matches!(
        boot.screen,
        Screen::Paused | Screen::Options | Screen::ConfirmOverwrite | Screen::GameOver
    );
    let tw = measure_text(title, None, 52, 1.0).width;
    draw_text(
        title,
        (sw - tw) / 2.0,
        title_baseline(first_y, has_sub),
        52.0,
        WHITE,
    );

    // Subtítulos: valores de Opciones (visibles), contexto de la
    // confirmación de sobrescritura y aviso de hardcore en Game Over.
    let (sub, sub_size, sub_col): (Option<String>, u16, Color) = match boot.screen {
        Screen::Paused => (
            Some(format!(
                "Mundo: «{}»  ·  Versión: v{}  ·  Trucos: {}",
                boot.world_name,
                save::GAME_VERSION,
                if boot.cheats_enabled { "SÍ" } else { "NO" }
            )),
            20,
            Color::new(0.94, 0.96, 1.0, 1.0),
        ),
        Screen::Options => (
            Some(format!(
                "Sens: x{:.2}  ·  FOV: {:.0}°  ·  FPS: {}  ·  Escala: {}%  ·  Graf: {}  ·  Dificultad: {}",
                boot.sens_mult,
                boot.fov_deg,
                fps_limit_label(boot.fps_limit),
                boot.render_scale_pct,
                boot.graphics_quality.label(),
                boot.player.difficulty.label()
            )),
            20,
            Color::new(0.94, 0.96, 1.0, 1.0),
        ),
        Screen::ConfirmOverwrite => (
            Some(if boot.pending_world_name.is_empty() {
                "Se reemplazará la partida guardada al guardar (copia .bak)".to_string()
            } else {
                format!(
                    "Se reemplazará el mundo «{}» al guardar (copia .bak)",
                    boot.pending_world_name
                )
            }),
            20,
            Color::new(0.94, 0.96, 1.0, 1.0),
        ),
        Screen::GameOver => (
            Some("Este mundo es hardcore: no hay respawn".to_string()),
            20,
            Color::new(0.9, 0.3, 0.3, 1.0),
        ),
        _ => (None, 20, Color::new(0.92, 0.94, 0.98, 1.0)),
    };
    if let Some(sub) = sub {
        let stw = measure_text(&sub, None, sub_size, 1.0).width;
        draw_text(
            &sub,
            (sw - stw) / 2.0,
            subtitle_baseline(first_y),
            sub_size as f32,
            sub_col,
        );
    }

    // Botones.
    for (i, b) in buttons.iter().enumerate() {
        let r = button_rect(i, n, sw, sh);
        let selected = i == boot.menu_sel;
        let bg = if selected {
            Color::new(0.35, 0.42, 0.5, 1.0)
        } else {
            Color::new(0.13, 0.13, 0.15, 1.0)
        };
        draw_rectangle(r.x, r.y, r.w, r.h, bg);
        if selected {
            draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0, WHITE);
        }
        let dyn_label = match b.action {
            MenuAction::DifficultyCycle => {
                format!("Dificultad: {}", boot.player.difficulty.label())
            }
            MenuAction::GraphicsCycle => {
                format!("Gráficos: {}", boot.graphics_quality.label())
            }
            MenuAction::CheatsToggle => format!(
                "Trucos: {}",
                if boot.cheats_enabled { "SÍ" } else { "NO" }
            ),
            _ => b.label.to_string(),
        };
        let tw = measure_text(&dyn_label, None, 22, 1.0).width;
        // Fase 17A (wiki Hardcore trivia): los labels hardcore van en
        // ROJO (fiel a «Hardcore mode is written in red»).
        let label_color = match b.action {
            MenuAction::PlayHardcore | MenuAction::DeleteWorld => {
                Color::new(1.0, 0.42, 0.38, 1.0)
            }
            _ => {
                if selected {
                    WHITE
                } else {
                    Color::new(0.95, 0.96, 1.0, 1.0)
                }
            }
        };
        draw_text(
            &dyn_label,
            r.x + (r.w - tw) / 2.0,
            r.y + r.h / 2.0 + 7.0,
            22.0,
            label_color,
        );
    }

    // Corrección A2: error de carga visible en el menú principal (p. ej.
    // guardado corrupto o truncado), debajo de los botones. Antes solo se
    // imprimía en la consola y la pantalla no daba ninguna explicación.
    if matches!(boot.screen, Screen::MainMenu | Screen::Paused) {
        if n > 0 {
            let last = button_rect(n - 1, n, sw, sh);
            let mut y = last.y + last.h + 28.0;
            if boot.screen == Screen::Paused {
                if let Some(msg) = &boot.menu_notice {
                    let lw = measure_text(msg, None, 18, 1.0).width;
                    draw_text(
                        msg,
                        (sw - lw) / 2.0,
                        y,
                        18.0,
                        Color::new(0.72, 1.0, 0.78, 1.0),
                    );
                    y += 26.0;
                }
            }
            if let Some(msg) = &boot.menu_error {
                let lines = wrap_text(msg, 920.0, 18);
                let col = Color::new(1.0, 0.84, 0.80, 1.0);
                for line in lines {
                    let lw = measure_text(&line, None, 18, 1.0).width;
                    draw_text(&line, (sw - lw) / 2.0, y, 18.0, col);
                    y += 23.0;
                }
            }
        }
    }

    // Versión de la aplicación, protocolo, altura del mundo y formato,
    // bien visible en el menú principal.
    if boot.screen == Screen::MainMenu {
        let ver = format!(
            "CLIENTE: MineRust v{}  ·  Protocolo v{}  ·  Mundo {}×{}×{} (Y 0..{})  ·  Formato v{}",
            save::GAME_VERSION,
            crate::net::PROTOCOL_VERSION,
            crate::world::WORLD_SIZE_X,
            crate::world::WORLD_SIZE_Z,
            crate::world::WORLD_HEIGHT,
            crate::world::WORLD_HEIGHT - 1,
            save::FORMAT_VERSION
        );
        let vw = measure_text(&ver, None, 16, 1.0).width;
        draw_rectangle(12.0, 8.0, vw + 20.0, 28.0, Color::new(0.08, 0.11, 0.16, 0.95));
        draw_rectangle_lines(12.0, 8.0, vw + 20.0, 28.0, 1.5, Color::new(0.45, 0.68, 0.90, 0.9));
        draw_text(
            &ver,
            22.0,
            28.0,
            16.0,
            Color::new(0.90, 0.95, 1.0, 1.0),
        );
    }

    // Ayuda de navegación (específica de Game Over / confirmación).
    let hint = menu_hint(boot.screen);
    let hw = measure_text(hint, None, 16, 1.0).width;
    draw_text(
        hint,
        (sw - hw) / 2.0,
        sh - 22.0,
        16.0,
        Color::new(0.94, 0.96, 1.0, 0.95),
    );
}

/// Parte `text` en líneas de como máximo `max_w` píxeles (fuente `size`)
/// para mensajes de error del menú. Respeta los espacios entre palabras.
fn wrap_text(text: &str, max_w: f32, size: u16) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        let candidate = if cur.is_empty() {
            word.to_string()
        } else {
            format!("{} {}", cur, word)
        };
        if !cur.is_empty() && measure_text(&candidate, None, size, 1.0).width > max_w {
            lines.push(cur);
            cur = word.to_string();
        } else {
            cur = candidate;
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

/// Lee la entrada de menús (teclado + ratón) y devuelve la acción elegida.
/// Mut `menu_sel` (resalta el botón bajo el ratón).
pub fn handle_menu_input(boot: &mut crate::Boot) -> MenuAction {
    let sw = screen_width();
    let sh = screen_height();
    let buttons = buttons_for_network(
        boot.screen,
        save::save_exists(&boot.save_path),
        boot.net.is_connected(),
    );
    if buttons.is_empty() {
        return MenuAction::None;
    }
    if boot.menu_sel >= buttons.len() {
        boot.menu_sel = buttons.len() - 1;
    }
    let n = buttons.len();

    // --- Teclado ---
    if is_key_pressed(KeyCode::W) || is_key_pressed(KeyCode::Up) {
        boot.menu_sel = (boot.menu_sel + n - 1) % n;
    }
    if is_key_pressed(KeyCode::S) || is_key_pressed(KeyCode::Down) {
        boot.menu_sel = (boot.menu_sel + 1) % n;
    }
    let mut action = MenuAction::None;
    // Fase 17A: en el fin de juego hardcore el teclado NO activa el
    // botón (solo ratón) — el jugador puede tener Espacio pulsado al
    // morir (saltar) y un Enter/Space fantasma borraría el mundo sin
    // querer. «only offers a button to delete the world save».
    if (is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Space))
        && boot.screen != Screen::GameOver
    {
        action = buttons[boot.menu_sel].action;
    }
    if is_key_pressed(KeyCode::Escape) {
        action = match boot.screen {
            Screen::MainMenu => MenuAction::QuitApp,
            Screen::Paused => MenuAction::Resume,
            Screen::Options => MenuAction::BackFromOptions,
            // Corrección A1: Esc en la confirmación = cancelar (volver al
            // menú principal sin tocar la partida guardada).
            Screen::ConfirmOverwrite => MenuAction::CancelConfirm,
            // El inventario, la mesa de trabajo, el horno, el cofre, la
            // mesa de encantamiento, la mesa de brewing y los créditos
            // del End procesan su propia entrada (E/Esc/Espacio cierran).
            // Fase 17A: el fin de juego hardcore NO tiene Esc — la
            // única salida es el botón («only offers a button to delete
            // the world save») o cerrar la ventana (documentado).
            // Fase 17D: el árbol de logros también procesa su propia
            // entrada (Esc → pausa vía achievements::handle_tree_input).
            Screen::Worlds | Screen::WorldName | Screen::Multiplayer => MenuAction::None,
            Screen::Playing
            | Screen::Inventory
            | Screen::CraftingTable
            | Screen::Furnace
            | Screen::Chest
            | Screen::EnchantingTable
            | Screen::BrewingStand
            | Screen::Credits
            | Screen::GameOver
            | Screen::Achievements => MenuAction::None,
        };
    }

    // --- Ratón: hover resalta, clic activa ---
    let (mx, my) = mouse_position();
    for (i, b) in buttons.iter().enumerate() {
        let r = button_rect(i, n, sw, sh);
        if mx >= r.x && mx <= r.x + r.w && my >= r.y && my <= r.y + r.h {
            boot.menu_sel = i;
            if is_mouse_button_pressed(MouseButton::Left) {
                action = b.action;
            }
        }
    }
    if action != MenuAction::None {
        boot.audio.play_cue(crate::audio::AudioCue::MenuClick);
    }
    action
}

fn connect_server_now(boot: &mut crate::Boot) {
    let name = crate::net::sanitize_name(&boot.player_name);
    boot.player_name = name.clone();
    let raw = boot.mp_address.trim();
    let addr = crate::net::parse_invite(raw).unwrap_or_else(|| raw.to_string());
    let addr = match crate::net::normalize_address(&addr) {
        Ok(a) => a,
        Err(e) => {
            boot.mp_status = format!("Error: {}", e);
            return;
        }
    };
    boot.mp_address = addr.clone();
    // Comprobación temprana de la versión con el último ping conocido; el
    // handshake vuelve a validarla de forma autoritativa.
    if let Some(Ok(st)) = boot.mp_ping.get(&addr) {
        if !crate::net::versions_compatible(save::GAME_VERSION, &st.version) {
            boot.mp_status = format!(
                "Error: {}",
                crate::net::version_mismatch_message(save::GAME_VERSION, &st.version)
            );
            return;
        }
        if st.protocol != crate::net::PROTOCOL_VERSION {
            boot.mp_status = format!(
                "Error: ERROR DE VERSIÓN: protocolo incompatible — cliente v{} (protocolo v{}), servidor v{} (protocolo v{})",
                save::GAME_VERSION,
                crate::net::PROTOCOL_VERSION,
                st.version,
                st.protocol
            );
            return;
        }
    }
    match boot.net.connect_with_password(&addr, &name, &boot.mp_password) {
        Ok(()) => {
            boot.mp_server_version.clear();
            boot.mp_server_protocol = 0;
            boot.mp_status = format!(
                "Conectando a {} como {}…",
                boot.net.address(),
                name
            );
        }
        Err(e) => {
            boot.mp_status = format!("Error: {}", e);
        }
    }
}

/// Aplica una acción de menú al estado del juego. `quit` se pone a true para
/// salir de la aplicación. Las acciones de mundo ("Jugar", "Continuar",
/// "Guardar y salir") llaman a las funciones de `main.rs`.
pub fn apply_action(boot: &mut crate::Boot, action: MenuAction, quit: &mut bool) {
    match action {
        MenuAction::None => {}
        MenuAction::Play => {
            boot.menu_error = None;
            crate::start_new_world(boot, false);
        }
        // Mejora 1: «Jugar — mundo creativo» — mundo nuevo en modo
        // Creativo (el modo viaja en el guardado como cualquier otro).
        MenuAction::PlayCreative => {
            boot.menu_error = None;
            crate::start_new_world_mode(
                boot,
                false,
                crate::player::GameMode::Creative,
            );
        }
        // Fase 17A (wiki Hardcore): «Jugar — mundo hardcore» — misma
        // ranura única (sobrescribe el archivo al guardar), mundo SIN
        // respawn.
        MenuAction::PlayHardcore => {
            boot.menu_error = None;
            crate::start_new_world(boot, true);
        }
        // Corrección A1: el jugador confirmó en `ConfirmOverwrite` que
        // quiere empezar un mundo nuevo existiendo guardado. Se crea el
        // mundo pedido (normal, creativo o hardcore) y, al guardar,
        // `save_world` conservará la partida anterior en `.bak`.
        MenuAction::ConfirmNewWorld => {
            boot.menu_error = None;
            let hc = boot.pending_hardcore;
            let creative = boot.pending_creative && !hc;
            let pending_name = if boot.pending_world_name.is_empty() {
                None
            } else {
                Some(boot.pending_world_name.clone())
            };
            let cheats = boot.pending_cheats;
            crate::start_new_world_named_cheats(
                boot,
                hc,
                if creative {
                    crate::player::GameMode::Creative
                } else {
                    crate::player::GameMode::Survival
                },
                pending_name.as_deref(),
                cheats,
            );
        }
        // Corrección A1: cancelar la confirmación: vuelta al menú principal
        // sin tocar el guardado.
        MenuAction::CancelConfirm => {
            boot.screen = Screen::MainMenu;
            boot.menu_sel = 0;
            boot.pending_hardcore = false;
            boot.pending_creative = false;
            boot.pending_cheats = false;
            boot.pending_world_name.clear();
        }
        // Fase 17A (wiki Hardcore): botón único del fin de juego —
        // BORRA el archivo de guardado y vuelve al menú principal. El
        // mundo en memoria queda inaccesible (el menú principal solo
        // ofrece «Continuar» si existe el archivo). Se resetean los
        // flags de sesión hardcore/autosave: el mundo borrado no debe
        // autosavear jamás.
        MenuAction::DeleteWorld => {
            let path = boot.save_path.clone();
            // Corrección A1: «Borrar el mundo» solo puede borrar el
            // guardado de ESTE mundo hardcore. Un mundo hardcore recién
            // creado (nunca guardado, `loaded_from_file == false`) no
            // tiene archivo propio en disco: si existía un
            // `mundo.mcworld` de una partida normal anterior, se
            // CONSERVA intacto (antes se borraba el mundo de otro).
            if boot.hardcore && boot.loaded_from_file {
                match std::fs::remove_file(&path) {
                    Ok(()) => println!("[hardcore] mundo borrado: '{}' eliminado", path),
                    Err(e) => eprintln!(
                        "[hardcore] no se pudo borrar '{}': {}",
                        path, e
                    ),
                }
            } else {
                println!(
                    "[hardcore] mundo actual sin guardar: no se borra '{}' (se conserva la partida anterior)",
                    path
                );
            }
            boot.hardcore = false;
            boot.loaded_from_file = false;
            boot.hardcore_death_handled = false;
            boot.screen = Screen::MainMenu;
            boot.menu_sel = 0;
        }
        MenuAction::Continue => {
            let path = boot.save_path.clone();
            match crate::load_save_into_boot(boot, &path) {
                Ok(msg) => {
                    boot.menu_error = None;
                    boot.menu_notice = None;
                    println!("[menu] {}", msg);
                }
                Err(e) => {
                    // Corrección A2: además del log, el error se muestra
                    // en pantalla (menú principal) para que el jugador
                    // sepa por qué «Continuar» no hace nada.
                    eprintln!("[menu] no se pudo cargar '{}': {}", path, e);
                    boot.menu_error =
                        Some(format!("No se pudo cargar la partida: {}", e));
                }
            }
        }
        MenuAction::OpenOptions => {
            boot.options_return = boot.screen;
            boot.screen = Screen::Options;
            boot.menu_sel = 0;
        }
        MenuAction::OpenWorlds => {
            open_worlds(boot);
        }
        MenuAction::OpenMultiplayer => {
            boot.screen = Screen::Multiplayer;
            boot.menu_sel = 0;
            boot.mp_focus = 0;
            boot.mp_status.clear();
            boot.menu_error = None;
            boot.mp_invite.clear();
            if boot.player_name.trim().is_empty() {
                boot.player_name = crate::net::default_player_name();
            }
            let data = crate::net::ClientData::load(&boot.client_data_path);
            boot.mp_saved = data
                .servers
                .into_iter()
                .filter(|s| !s.address.starts_with("local:"))
                .take(8)
                .collect();
            boot.mp_ping_timer = 0.0;
            if boot.mp_lan.is_none() {
                boot.mp_lan = Some(crate::net::LanScanner::start());
            }
        }
        MenuAction::BackFromMultiplayer => {
            boot.net.disconnect();
            boot.mp_lan = None;
            boot.screen = Screen::MainMenu;
            boot.menu_sel = 0;
            boot.mp_status.clear();
            boot.mp_server_version.clear();
            boot.mp_server_protocol = 0;
            boot.mp_password.clear();
        }
        MenuAction::ConnectServer => {
            connect_server_now(boot);
        }
        MenuAction::ReconnectServer => {
            if let Some(last) = boot.mp_saved.first().cloned() {
                boot.mp_address = last.address;
                if !last.name.is_empty() {
                    boot.player_name = last.name;
                }
            } else if let Some(lan) = boot.mp_lan.as_ref().and_then(|l| l.servers().into_iter().next()) {
                boot.mp_address = lan.address;
            }
            connect_server_now(boot);
        }
        MenuAction::DisconnectServer => {
            boot.net.disconnect();
            boot.world.net_client_mode = false;
            let _ = boot.world.drain_net_outbox();
            boot.net_pending_edits.clear();
            boot.mp_lan = None;
            boot.mp_server_version.clear();
            boot.mp_server_protocol = 0;
            boot.mp_status = "Desconectado del servidor.".to_string();
            boot.chat_open = false;
            boot.chat_input.clear();
            boot.rules_overlay_timer = 0.0;
            boot.screen = Screen::MainMenu;
            boot.menu_sel = 0;
            boot.menu_error = None;
            boot.menu_notice = None;
        }
        MenuAction::HostLocalServer => {
            let name = crate::net::sanitize_name(&boot.player_name);
            boot.player_name = name.clone();
            let raw = boot.mp_address.trim();
            let parsed_addr = crate::net::parse_invite(raw).unwrap_or_else(|| raw.to_string());
            let port = parsed_addr
                .rsplit(':')
                .next()
                .and_then(|s| s.parse::<u16>().ok())
                .filter(|&p| p > 0)
                .unwrap_or(crate::net::DEFAULT_PORT);
            let mut settings = crate::net::ServerSettings::load_file(std::path::Path::new(
                "servidor.properties",
            ))
            .ok()
            .flatten()
            .unwrap_or_default();
            settings.bind = "0.0.0.0".to_string();
            settings.port = port;
            settings.save_path = Some("servidor.mcworld".to_string());
            if settings.motd.trim().is_empty() {
                settings.motd = "MineRust servidor local".to_string();
            }
            settings.lan_announce = true;
            settings.difficulty = boot.player.difficulty.to_u8();
            match boot.net.host_and_connect_with_settings(&settings, &name, &boot.mp_password) {
                Ok(addr) => {
                    let real_port = boot.net.local_port().unwrap_or(port);
                    let ip = crate::net::local_lan_ip()
                        .map(|v| v.to_string())
                        .unwrap_or_else(|| "127.0.0.1".to_string());
                    boot.mp_invite = crate::net::format_invite(&format!("{}:{}", ip, real_port));
                    boot.mp_address = format!("127.0.0.1:{}", real_port);
                    boot.mp_status = format!(
                        "Servidor local iniciado en {} · invitación: {}",
                        addr, boot.mp_invite
                    );
                }
                Err(e) => {
                    boot.mp_status = format!("No se pudo crear el servidor: {}", e);
                }
            }
        }
        MenuAction::CopyInvite => {
            let raw = boot.mp_address.trim();
            let base = crate::net::parse_invite(raw).unwrap_or_else(|| raw.to_string());
            let invite = if !boot.mp_invite.is_empty() {
                boot.mp_invite.clone()
            } else {
                match crate::net::normalize_address(&base) {
                    Ok(a) => crate::net::format_invite(&a),
                    Err(_) => crate::net::format_invite(&base),
                }
            };
            macroquad::miniquad::window::clipboard_set(&invite);
            boot.mp_status = format!("Invitación copiada al portapapeles: {}", invite);
        }
        MenuAction::BackFromWorlds => {
            boot.screen = Screen::MainMenu;
            boot.menu_sel = 0;
            boot.menu_error = None;
        }
        MenuAction::LoadSelectedWorld => {
            if let Some(info) = boot.worlds.get(boot.worlds_sel).cloned() {
                let path = info.path.clone();
                match crate::load_save_into_boot(boot, &path) {
                    Ok(msg) => {
                        boot.menu_error = None;
                        boot.menu_notice = None;
                        println!("[menu] {}", msg);
                    }
                    Err(e) => {
                        eprintln!("[menu] no se pudo cargar '{}': {}", path, e);
                        boot.screen = Screen::Worlds;
                        boot.menu_error = Some(format!(
                            "No se pudo cargar «{}»: {}",
                            info.name, e
                        ));
                    }
                }
            }
        }
        MenuAction::OpenSaveAs => {
            open_world_name_screen(boot, NamePurpose::SaveAs);
        }
        MenuAction::ConfirmWorldName => {
            let raw = boot.name_input.trim().to_string();
            if raw.is_empty() {
                boot.menu_error = Some("Escribe un nombre para el mundo.".to_string());
                return;
            }
            let name = save::sanitize_world_name(&raw);
            let purpose = boot.name_purpose;
            if purpose == NamePurpose::SaveAs {
                match crate::save_as_named_world(boot, &name) {
                    Ok((saved_name, path, bytes)) => {
                        boot.screen = Screen::Paused;
                        boot.menu_sel = 0;
                        boot.menu_error = None;
                        boot.menu_notice = Some(format!(
                            "Mundo guardado como «{}» (v{}, {} bytes)",
                            saved_name,
                            save::GAME_VERSION,
                            bytes
                        ));
                        println!(
                            "[menu] mundo guardado como «{}» en '{}' ({} bytes, v{})",
                            saved_name, path, bytes, save::GAME_VERSION
                        );
                    }
                    Err(e) => {
                        boot.menu_error = Some(format!("No se pudo guardar: {}", e));
                    }
                }
                return;
            }
            let hardcore = purpose == NamePurpose::NewHardcore;
            let mode = if purpose == NamePurpose::NewCreative {
                crate::player::GameMode::Creative
            } else {
                crate::player::GameMode::Survival
            };
            let path = save::named_save_path(&name);
            if save::save_exists(&path) {
                boot.pending_hardcore = hardcore;
                boot.pending_creative = purpose == NamePurpose::NewCreative;
                boot.pending_world_name = name;
                boot.screen = Screen::ConfirmOverwrite;
                boot.menu_sel = 1; // «Cancelar» por defecto.
                boot.menu_error = None;
            } else {
                boot.menu_error = None;
                let cheats = boot.pending_cheats;
                crate::start_new_world_named_cheats(boot, hardcore, mode, Some(&name), cheats);
            }
        }
        MenuAction::CancelWorldName => {
            if boot.name_purpose.is_save_as() {
                boot.screen = Screen::Paused;
            } else {
                boot.screen = Screen::MainMenu;
            }
            boot.menu_sel = 0;
            boot.menu_error = None;
            boot.name_input.clear();
            boot.pending_cheats = false;
        }
        MenuAction::BackFromOptions => {
            boot.screen = boot.options_return;
            boot.menu_sel = 0;
        }
        // Fase 17D (wiki Achievement): «Logros» — abre el árbol de
        // logros desde la pausa. El mundo queda congelado (mismo
        // criterio que las GUI de bloque).
        MenuAction::OpenAchievements => {
            boot.screen = Screen::Achievements;
            boot.menu_sel = 0;
        }
        // Fase 17D: Esc/«Volver» del árbol de logros → vuelve a la
        // PAUSA (el árbol solo se abre desde ahí — ROADMAP 17D §5).
        MenuAction::BackFromAchievements => {
            boot.screen = Screen::Paused;
            boot.menu_sel = 0;
        }
        MenuAction::QuitApp => *quit = true,
        MenuAction::Resume => {
            boot.screen = Screen::Playing;
            boot.menu_sel = 0;
            boot.menu_notice = None;
            boot.menu_error = None;
        }
        MenuAction::SaveNow => {
            let path = boot.save_path.clone();
            match crate::save_boot_to(boot, &path) {
                Ok(bytes) => {
                    boot.loaded_from_file = true;
                    boot.menu_error = None;
                    boot.menu_notice = Some(format!(
                        "Mundo «{}» guardado (v{}, {} bytes)",
                        boot.world_name,
                        save::GAME_VERSION,
                        bytes
                    ));
                    println!(
                        "[menu] mundo «{}» guardado en '{}' ({} bytes)",
                        boot.world_name, path, bytes
                    );
                }
                Err(e) => {
                    boot.menu_notice = None;
                    boot.menu_error = Some(format!("No se pudo guardar: {}", e));
                    eprintln!("[menu] error al guardar '{}': {}", path, e);
                }
            }
        }
        MenuAction::SaveAndQuit => {
            let path = boot.save_path.clone();
            match crate::save_boot_to(boot, &path) {
                Ok(bytes) => println!(
                    "[menu] mundo «{}» guardado en '{}' ({} bytes, v{})",
                    boot.world_name, path, bytes, save::GAME_VERSION
                ),
                Err(e) => eprintln!("[menu] error al guardar '{}': {}", path, e),
            }
            *quit = true;
        }
        MenuAction::QuitNoSave => *quit = true,
        MenuAction::SensDown => boot.sens_mult = (boot.sens_mult / 1.25).max(0.1),
        MenuAction::SensUp => boot.sens_mult = (boot.sens_mult * 1.25).min(10.0),
        MenuAction::FovDown => {
            boot.fov_deg = (boot.fov_deg - 5.0).max(30.0);
            boot.cam.fovy = boot.fov_deg.to_radians();
        }
        MenuAction::FovUp => {
            boot.fov_deg = (boot.fov_deg + 5.0).min(110.0);
            boot.cam.fovy = boot.fov_deg.to_radians();
        }
        MenuAction::FpsDown => boot.fps_limit = fps_limit_step(boot.fps_limit, false),
        MenuAction::FpsUp => boot.fps_limit = fps_limit_step(boot.fps_limit, true),
        MenuAction::ScaleDown => {
            boot.render_scale_pct = render_scale_step(boot.render_scale_pct, false)
        }
        MenuAction::ScaleUp => {
            boot.render_scale_pct = render_scale_step(boot.render_scale_pct, true)
        }
        MenuAction::GraphicsCycle => {
            boot.graphics_quality = boot.graphics_quality.next();
        }
        MenuAction::DifficultyCycle => {
            boot.player.difficulty = boot.player.difficulty.next();
        }
        MenuAction::CheatsToggle => {
            if !boot.net.is_connected() {
                boot.cheats_enabled = !boot.cheats_enabled;
                boot.menu_error = None;
                boot.menu_notice = Some(if boot.cheats_enabled {
                    "Trucos activados: pulsa T o / en el juego (/gamemode creative, /give, /tp…)".to_string()
                } else {
                    "Trucos desactivados.".to_string()
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn main_menu_buttons_include_continue_only_with_save() {
        // Fase 17A: el ítem «Jugar — mundo hardcore» va en rojo.
        // Mejora 1 (17-dic-2026): se añade «Jugar · mundo creativo» entre
        // el mundo normal y el hardcore.
        let without = buttons_for(Screen::MainMenu, false);
        assert_eq!(without.len(), 7);
        assert_eq!(without[0].action, MenuAction::Play);
        assert_eq!(without[1].action, MenuAction::PlayCreative);
        assert_eq!(without[1].label, "Jugar · mundo creativo");
        assert_eq!(without[2].action, MenuAction::PlayHardcore);
        assert_eq!(without[3].action, MenuAction::OpenWorlds);
        assert_eq!(without[3].label, "Mundos guardados");
        assert_eq!(without[4].action, MenuAction::OpenMultiplayer);
        assert_eq!(without[4].label, "Multijugador");
        assert_eq!(without[5].action, MenuAction::OpenOptions);
        assert_eq!(without[6].action, MenuAction::QuitApp);
        let with = buttons_for(Screen::MainMenu, true);
        assert_eq!(with.len(), 8);
        assert_eq!(with[1].action, MenuAction::PlayCreative);
        assert_eq!(with[2].action, MenuAction::PlayHardcore);
        assert_eq!(with[3].action, MenuAction::OpenWorlds);
        assert_eq!(with[4].action, MenuAction::OpenMultiplayer);
        assert_eq!(with[5].action, MenuAction::Continue);
        assert_eq!(with[7].action, MenuAction::QuitApp);
    }

    /// Fase 17A (wiki Hardcore): el fin de juego ofrece UN ÚNICO
    /// botón — «only offers a button to delete the world save».
    #[test]
    fn game_over_screen_has_only_delete_button() {
        let go = buttons_for(Screen::GameOver, true);
        assert_eq!(go.len(), 1);
        assert_eq!(go[0].action, MenuAction::DeleteWorld);
        assert_eq!(go[0].label, "Borrar el mundo");
    }

    #[test]
    fn pause_menu_actions_match_wiki() {
        // Wiki Game Menu: volver al juego, opciones, guardar y salir, salir.
        // Fase 17D: se inserta «Logros» tras Opciones (fiel al menú de
        // pausa vanilla Beta 1.9 / 1.0; ROADMAP 17D §5).
        let p = buttons_for(Screen::Paused, false);
        assert_eq!(p.len(), 8);
        assert_eq!(p[0].action, MenuAction::Resume);
        assert_eq!(p[1].action, MenuAction::OpenOptions);
        assert_eq!(p[2].action, MenuAction::OpenAchievements);
        assert_eq!(p[3].action, MenuAction::CheatsToggle);
        assert_eq!(p[3].label, "Trucos: NO");
        assert_eq!(p[4].action, MenuAction::SaveNow);
        assert_eq!(p[4].label, "Guardar mundo");
        assert_eq!(p[5].action, MenuAction::OpenSaveAs);
        assert_eq!(p[5].label, "Guardar como...");
        assert_eq!(p[6].action, MenuAction::SaveAndQuit);
        assert_eq!(p[7].action, MenuAction::QuitNoSave);
    }

    #[test]
    fn button_layout_is_centered_and_within_screen() {
        let sw = 1280.0;
        let sh = 720.0;
        let n = 4;
        for i in 0..n {
            let r = button_rect(i, n, sw, sh);
            assert!(r.x >= 0.0 && r.x + r.w <= sw);
            assert!(r.y >= 0.0 && r.y + r.h <= sh);
        }
        // Simétricos respecto al centro horizontal.
        let r0 = button_rect(0, n, sw, sh);
        assert!((r0.x + r0.w / 2.0 - sw / 2.0).abs() < 0.01);
    }

    #[test]
    fn screen_names() {
        assert_eq!(Screen::MainMenu.name(), "menu");
        assert_eq!(Screen::Playing.name(), "playing");
        assert_eq!(Screen::Paused.name(), "paused");
        assert_eq!(Screen::Options.name(), "options");
        assert_eq!(Screen::Inventory.name(), "inventory");
        assert_eq!(Screen::CraftingTable.name(), "crafting");
        assert_eq!(Screen::Furnace.name(), "furnace");
        // Fase 17A: el campo "screen" de STATE expone "game_over".
        assert_eq!(Screen::GameOver.name(), "game_over");
        // Fase 17D: el árbol de logros expone "achievements".
        assert_eq!(Screen::Achievements.name(), "achievements");
        // Corrección A1: confirmación de sobrescritura.
        assert_eq!(Screen::ConfirmOverwrite.name(), "confirm");
        // Varios mundos con nombre y versión.
        assert_eq!(Screen::Worlds.name(), "worlds");
        assert_eq!(Screen::WorldName.name(), "world_name");
        assert_eq!(Screen::Multiplayer.name(), "multiplayer");
    }

    /// Corrección A1: la confirmación de sobrescritura tiene dos botones
    /// («Sobrescribir y jugar» / «Cancelar») y se pide SOLO al pulsar
    /// Jugar (normal o hardcore) desde el menú principal habiendo guardado.
    #[test]
    fn overwrite_confirmation_rules() {
        let b = buttons_for(Screen::ConfirmOverwrite, true);
        assert_eq!(b.len(), 2);
        assert_eq!(b[0].action, MenuAction::ConfirmNewWorld);
        assert_eq!(b[1].action, MenuAction::CancelConfirm);
        assert_eq!(b[1].label, "Cancelar");
        assert!(needs_overwrite_confirm(Screen::MainMenu, MenuAction::Play, true));
        assert!(needs_overwrite_confirm(
            Screen::MainMenu,
            MenuAction::PlayCreative,
            true
        ));
        assert!(needs_overwrite_confirm(
            Screen::MainMenu,
            MenuAction::PlayHardcore,
            true
        ));
        // Sin guardado no hay nada que confirmar.
        assert!(!needs_overwrite_confirm(Screen::MainMenu, MenuAction::Play, false));
        // Otras acciones o pantallas no pasan por la confirmación.
        assert!(!needs_overwrite_confirm(
            Screen::MainMenu,
            MenuAction::Continue,
            true
        ));
        assert!(!needs_overwrite_confirm(
            Screen::MainMenu,
            MenuAction::OpenOptions,
            true
        ));
        assert!(!needs_overwrite_confirm(Screen::Paused, MenuAction::Play, true));
        assert!(!needs_overwrite_confirm(
            Screen::ConfirmOverwrite,
            MenuAction::ConfirmNewWorld,
            true
        ));
    }

    /// Corrección B3: con cualquier número de botones el título y el
    /// subtítulo quedan por encima del primer botón (antes el título lo
    /// pisaba con 5 botones/opciones y el subtítulo de valores quedaba
    /// tapado por completo).
    #[test]
    fn title_and_subtitle_clear_first_button() {
        let (sw, sh) = (1280.0f32, 720.0f32);
        for (screen, n, save) in [
            (Screen::MainMenu, 7usize, false),
            (Screen::MainMenu, 8, true),
            (Screen::Paused, 8, true),
            (Screen::Options, 11, true),
            (Screen::ConfirmOverwrite, 2, true),
            (Screen::GameOver, 1, true),
        ] {
            assert_eq!(buttons_for(screen, save).len(), n, "{:?}", screen);
            let first = button_rect(0, n, sw, sh);
            let has_sub = matches!(
                screen,
                Screen::Paused | Screen::Options | Screen::ConfirmOverwrite | Screen::GameOver
            );
            let ty = title_baseline(first.y, has_sub);
            // Fuente de 52 px: la caja del título (con descendentes) queda
            // al menos 8 px por encima del borde superior del botón.
            assert!(
                ty + 12.0 < first.y,
                "{:?} n={}: título {} pisa botón {}",
                screen, n, ty, first.y
            );
            assert!(ty - 50.0 > 0.0, "{:?}: título fuera de pantalla", screen);
            if has_sub {
                let sy = subtitle_baseline(first.y);
                assert!(sy < first.y - 8.0, "{:?}: subtítulo pisa el botón", screen);
                assert!(sy - ty > 30.0, "{:?}: subtítulo encima del título", screen);
            }
        }
    }

    /// Optimización (rendimiento): los botones de Opciones permiten
    /// limitar los FPS (30/60/120/ilimitado) y la escala de render
    /// (50/75/100 %) sin salirse de los niveles válidos.
    #[test]
    fn performance_options_cycle_through_levels() {
        assert_eq!(fps_limit_step(30, false), 30);
        assert_eq!(fps_limit_step(30, true), 60);
        assert_eq!(fps_limit_step(60, true), 120);
        assert_eq!(fps_limit_step(120, true), 0);
        assert_eq!(fps_limit_step(0, true), 0);
        assert_eq!(fps_limit_step(0, false), 120);
        assert_eq!(fps_limit_step(60, false), 30);
        assert_eq!(fps_limit_step(999, true), 120);
        assert_eq!(fps_limit_label(0), "Ilimitado");
        assert_eq!(fps_limit_label(60), "60");

        assert_eq!(render_scale_step(50, false), 50);
        assert_eq!(render_scale_step(50, true), 75);
        assert_eq!(render_scale_step(75, true), 100);
        assert_eq!(render_scale_step(100, true), 100);
        assert_eq!(render_scale_step(100, false), 75);
        assert_eq!(render_scale_step(75, false), 50);
        assert_eq!(render_scale_step(1, true), 100);

        let opts: Vec<MenuAction> = buttons_for(Screen::Options, false)
            .iter()
            .map(|b| b.action)
            .collect();
        for a in [
            MenuAction::FpsDown,
            MenuAction::FpsUp,
            MenuAction::ScaleDown,
            MenuAction::ScaleUp,
        ] {
            assert!(opts.contains(&a), "falta acción {:?} en Opciones", a);
        }
        // 11 botones (4 de sens/FOV + 4 de rendimiento + Gráficos + Dificultad + Volver) caben.
        assert_eq!(opts.len(), 11);
        assert!(opts.contains(&MenuAction::DifficultyCycle));
        assert!(opts.contains(&MenuAction::GraphicsCycle));
        assert!(
            buttons_for(Screen::Options, false)
                .iter()
                .any(|b| b.label.starts_with("Gráficos:")),
            "falta el botón de calidad gráfica en Opciones"
        );
    }

    /// Optimización: en 1024×600 (ventana escalable / pantalla completa
    /// de portátil) los 9 botones de Opciones se compactan y dejan sitio
    /// al título y a la ayuda; en 1280×720 se mantiene el reparto previo.
    #[test]
    fn options_fit_small_screen_height() {
        let (sw, sh) = (1024.0f32, 600.0f32);
        let opts = buttons_for(Screen::Options, false);
        let n = opts.len();
        let first = button_rect(0, n, sw, sh);
        let last = button_rect(n - 1, n, sw, sh);
        assert!(first.y >= 108.0, "título cortado: first_y={}", first.y);
        assert!(last.y + last.h <= sh - 24.0, "botones pisan la ayuda");
        // Sin solapamientos.
        for i in 1..n {
            let a = button_rect(i - 1, n, sw, sh);
            let b = button_rect(i, n, sw, sh);
            assert!(b.y >= a.y + a.h, "solape entre {} y {}", i - 1, i);
        }
        // A 1280×720 con 11 botones se conserva el alto normal (42) y el
        // bloque se desplaza a y0=108 para no pisar título/subtítulo.
        let r = button_rect(0, n, 1280.0, 720.0);
        assert_eq!(r.h, BTN_H);
        assert_eq!(r.y, 108.0);
        let last720 = button_rect(n - 1, n, 1280.0, 720.0);
        assert!(last720.y + last720.h <= 720.0 - 24.0);
    }

    /// Corrección B1/C6: ninguna etiqueta, ayuda o subtítulo visible de
    /// menú usa los glifos ausentes «—» (U+2014) ni «−» (U+2212), y la
    /// ayuda de Game Over es específica (el teclado no activa el botón).
    #[test]
    fn menu_strings_have_no_missing_glyphs_and_specific_hints() {
        for screen in [
            Screen::MainMenu,
            Screen::Paused,
            Screen::Options,
            Screen::ConfirmOverwrite,
            Screen::GameOver,
            Screen::Achievements,
            Screen::Worlds,
            Screen::WorldName,
            Screen::Multiplayer,
        ] {
            for save in [false, true] {
                for b in buttons_for(screen, save) {
                    for bad in ['\u{2014}', '\u{2212}'] {
                        assert!(
                            !b.label.contains(bad),
                            "glifo ausente en «{}» ({:?})",
                            b.label, screen
                        );
                    }
                }
            }
            let hint = menu_hint(screen);
            assert!(!hint.contains('\u{2014}') && !hint.contains('\u{2212}'), "{:?}", screen);
        }
        let generic = menu_hint(Screen::Paused);
        let go = menu_hint(Screen::GameOver);
        assert_ne!(generic, go);
        assert!(go.contains("clic") && !go.contains("Enter"), "ayuda Game Over: {}", go);
        let cf = menu_hint(Screen::ConfirmOverwrite);
        assert!(cf.contains("Esc: cancelar"), "ayuda confirmación: {}", cf);
    }

    /// Varios mundos con nombre: textos de la pantalla de nombre, ayudas
    /// y que la lista de mundos no use botones genéricos (se navega con
    /// W/S/Enter/Esc y ratón sobre las filas).
    #[test]
    fn multiplayer_paste_shortcuts_and_field_sanitizers() {
        // Atajos multiplataforma: Ctrl+V (Windows/Linux), Cmd+V (macOS),
        // Shift+Insert (X11/terminales).
        assert!(paste_shortcut_pressed(true, false, false, true, false));
        assert!(paste_shortcut_pressed(false, true, false, true, false));
        assert!(paste_shortcut_pressed(false, false, true, false, true));
        assert!(!paste_shortcut_pressed(false, true, false, false, true));
        assert!(!paste_shortcut_pressed(false, false, true, true, false));
        // Direcciones: IP, dominio, IPv6 y espacios/saltos de línea.
        assert_eq!(
            sanitize_address_field("  192.168.1.42:25565\n", 64),
            "192.168.1.42:25565"
        );
        assert_eq!(
            sanitize_address_field("mi-servidor.example:1234", 64),
            "mi-servidor.example:1234"
        );
        assert_eq!(
            sanitize_address_field("[2001:db8::1]:25565", 64),
            "[2001:db8::1]:25565"
        );
        assert_eq!(sanitize_address_field("1.2.3.4 5", 4), "1.2.");
        // Nombres: letras/números/_/- filtrando símbolos y espacios.
        assert_eq!(sanitize_player_name_field("  Ana_01!! ", 16), "Ana_01");
        assert_eq!(sanitize_player_name_field("abcdefghijklmnopqrst", 16), "abcdefghijklmnop");
        assert_eq!(sanitize_player_name_field("!!!", 16), "");
        let fields = multiplayer_field_rects(1280.0, 720.0);
        assert_eq!(fields.len(), 3);
        assert!(fields[1].y > fields[0].y && fields[2].y > fields[1].y);
        assert_eq!(sanitize_password_field("ab c\n!d", 3), "abc");
        assert_eq!(sanitize_password_field("  ", 64), "");
        let buttons = multiplayer_button_rects(1280.0, 720.0);
        assert_eq!(buttons.len(), 5);
        assert!(buttons.iter().all(|r| r.x >= 0.0 && r.x + r.w <= 1280.0));
        let net_pause = buttons_for_network(Screen::Paused, true, true);
        assert_eq!(net_pause.len(), 4);
        assert!(net_pause.iter().any(|b| b.action == MenuAction::DisconnectServer));
        assert!(menu_hint(Screen::Multiplayer).contains("Ctrl+V"));
        assert!(menu_hint(Screen::Multiplayer).contains("Tab"));
    }

    #[test]
    fn world_name_and_worlds_screen_contract() {
        assert_eq!(NamePurpose::NewSurvival.title(), "Nuevo mundo");
        assert_eq!(NamePurpose::NewCreative.title(), "Nuevo mundo creativo");
        assert_eq!(NamePurpose::NewHardcore.title(), "Nuevo mundo hardcore");
        assert_eq!(NamePurpose::SaveAs.title(), "Guardar como...");
        assert_eq!(NamePurpose::SaveAs.confirm_label(), "Guardar");
        assert_eq!(NamePurpose::NewSurvival.confirm_label(), "Crear mundo");
        assert!(NamePurpose::SaveAs.is_save_as());
        assert!(!NamePurpose::NewCreative.is_save_as());
        assert!(buttons_for(Screen::Worlds, true).is_empty());
        assert!(buttons_for(Screen::WorldName, true).is_empty());
        assert!(menu_hint(Screen::Worlds).contains("cargar"));
        assert!(menu_hint(Screen::WorldName).contains("Enter: confirmar"));
        assert!(menu_hint(Screen::WorldName).contains("Tab"));
        let r = name_cheats_rect(1280.0, 720.0);
        assert!(r.x >= 0.0 && r.x + r.w <= 1280.0 && r.y > 0.0);
        let main: Vec<MenuAction> = buttons_for(Screen::MainMenu, false)
            .iter()
            .map(|b| b.action)
            .collect();
        assert!(main.contains(&MenuAction::OpenWorlds));
        let paused: Vec<MenuAction> = buttons_for(Screen::Paused, false)
            .iter()
            .map(|b| b.action)
            .collect();
        assert!(paused.contains(&MenuAction::SaveNow));
        assert!(paused.contains(&MenuAction::OpenSaveAs));
    }

}
