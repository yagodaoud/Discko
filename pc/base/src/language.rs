//! Interface language. The Portuguese text is the key, and the English lives here.
//! Whoever doesn't call `choose` (the tests, for instance) sees Portuguese.
use std::sync::atomic::{AtomicBool, Ordering};

static ENGLISH: AtomicBool = AtomicBool::new(false);

/// "pt", "en", or anything else to follow the system.
pub fn choose(choice: &str) {
    let en = match choice { "pt" => false, "en" => true, _ => !system().to_lowercase().starts_with("pt") };
    ENGLISH.store(en, Ordering::Relaxed);
}
pub fn english() -> bool { ENGLISH.load(Ordering::Relaxed) }

/// The text in the person's language; whatever isn't in the list comes back unchanged.
pub fn tr(s: &str) -> &str { if english() { lookup(s).unwrap_or(s) } else { s } }
/// With a value in place of `{}`.
pub fn tr1(s: &str, v: impl std::fmt::Display) -> String { tr(s).replacen("{}", &v.to_string(), 1) }
/// With values in place of each `{}`, in order (replacement values containing `{}` are safe).
pub fn trn(s: &str, vals: &[String]) -> String {
    let mut out = tr(s).to_string();
    let mut from = 0;
    for v in vals {
        let Some(pos) = out[from..].find("{}") else { break };
        let at = from + pos;
        out.replace_range(at..at + 2, v);
        from = at + v.len();
    }
    out
}

fn lookup(s: &str) -> Option<&'static str> { TABLE.iter().find(|x| x.0 == s).map(|x| x.1) }

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetUserDefaultUILanguage() -> u16;
    fn GetLocaleInfoEx(name: *const u16, kind: u32, out: *mut u16, len: i32) -> i32;
}
#[cfg(windows)]
fn system() -> String {
    // the low 10 bits are the language; 0x16 is Portuguese
    if unsafe { GetUserDefaultUILanguage() } & 0x3ff == 0x16 { "pt".into() } else { "en".into() }
}
/// 12 or 24 hours is the system's taste, not the language's.
#[cfg(windows)]
pub fn twelve_hours() -> bool {
    let mut b = [0u16; 8];
    // LOCALE_ITIME: "0" is 12 hours
    let n = unsafe { GetLocaleInfoEx(std::ptr::null(), 0x23, b.as_mut_ptr(), b.len() as i32) };
    n > 0 && b[0] == b'0' as u16
}

#[cfg(not(windows))]
fn var(names: &[&str]) -> String { names.iter().filter_map(|n| std::env::var(n).ok()).find(|v| !v.is_empty()).unwrap_or_default() }
#[cfg(not(windows))]
fn system() -> String { var(&["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"]) }
/// 12 or 24 hours is the system's taste, not the language's.
#[cfg(not(windows))]
pub fn twelve_hours() -> bool { ["en_US", "en_CA", "en_AU", "en_PH"].iter().any(|l| var(&["LC_ALL", "LC_TIME", "LANG"]).starts_with(l)) }

const TABLE: &[(&str, &str)] = &[
    // new version
    ("Atualização disponível", "Update available"), ("Baixando… {}", "Downloading… {}"), ("Reiniciando…", "Restarting…"), ("Baixar pelo site", "Download from website"),
    // bar
    ("Esconder letra (L)", "Hide lyrics (L)"), ("Letra na parede (L)", "Lyrics on the wall (L)"), ("Temas da sala", "Room themes"), ("Mover para o próximo monitor", "Move to the next display"),
    ("Sair da tela cheia (F)", "Exit full screen (F)"), ("Tela cheia (F)", "Full screen (F)"), ("Soltar a barra", "Unpin the bar"), ("Fixar a barra", "Pin the bar"),
    ("Aleatório ligado", "Shuffle on"), ("Aleatório", "Shuffle"), ("Anterior (←)", "Previous (←)"), ("Pausar (Espaço)", "Pause (Space)"), ("Tocar (Espaço)", "Play (Space)"), ("Próxima (→)", "Next (→)"),
    ("Repetir", "Repeat"), ("Repetindo a lista", "Repeating the list"), ("Repetindo esta música", "Repeating this song"), ("Ajustes (Ctrl+,)", "Settings (Ctrl+,)"), ("Biblioteca e fila (Q)", "Library and queue (Q)"),
    ("Buscar (Ctrl+K)", "Search (Ctrl+K)"), ("Ligar o som", "Unmute"), ("Mudo", "Mute"), ("TEMAS DA SALA", "ROOM THEMES"),
    // themes
    ("Automático", "Automatic"), ("Do álbum", "Album"), ("Manhã", "Morning"), ("Noite", "Night"), ("Chuva", "Rain"), ("Entardecer", "Sunset"), ("Floresta", "Forest"), ("Hora dourada", "Golden hour"), ("Neve", "Snow"), ("Cidade", "City"),
    // room details
    ("DETALHES DA SALA", "ROOM DETAILS"), ("Luz do abajur", "Lamp brightness"), ("Tom do abajur", "Lamp warmth"), ("Da foto", "As is"), ("Mais fraca", "Dimmer"), ("Mais forte", "Brighter"), ("Mais frio", "Cooler"), ("Mais quente", "Warmer"),
    ("Toca-discos", "Turntable"), ("Vinho", "Burgundy"), ("Verde", "Green"), ("Azul", "Blue"), ("Preto", "Black"), ("Madeira", "Wood"), ("Carvalho", "Oak"), ("Freixo", "Ash"), ("Nogueira", "Walnut"), ("Ébano", "Ebony"),
    ("Clima", "Weather"), ("Do tema", "By theme"), ("Nada", "None"), ("Poeira", "Dust"), ("Voltar ao padrão", "Back to default"), ("Em todos os temas", "In every theme"),
    // room and clock
    ("Escolha um disco", "Pick a record"), ("Dê o play numa música e ela toca aqui", "Press play on a song and it plays here"), ("Dê o play no {} e ele toca aqui", "Press play in {} and it plays here"), ("Em pausa · {}", "Paused · {}"),
    // library
    ("Biblioteca", "Library"), ("Fechar (Esc)", "Close (Esc)"), ("Fechar", "Close"), ("Voltar (Esc)", "Back (Esc)"), ("Buscar músicas, artistas ou playlists", "Search songs, artists or playlists"), ("Fila", "Queue"), ("Recentes", "Recent"),
    ("Suas playlists aqui", "Your playlists here"), ("Conecte sua conta do Spotify para navegar pelas playlists, ver a fila e buscar músicas.", "Connect your Spotify account to browse playlists, see the queue and search for songs."),
    ("Nenhuma playlist encontrada na sua conta.", "No playlists found in your account."), ("Veja o que vem a seguir", "See what's up next"), ("Conecte sua conta do Spotify para acompanhar e pular músicas direto na fila.", "Connect your Spotify account to follow the queue and jump to any song in it."),
    ("TOCANDO AGORA", "NOW PLAYING"), ("A SEGUIR", "UP NEXT"), ("A fila aparece aqui quando tiver música tocando.", "The queue shows up here when music is playing."),
    ("Nada por aqui ainda. O que você ouvir vai aparecer na lista e na prateleira.", "Nothing here yet. What you listen to will show up here and on the shelf."), ("NOS SEUS RECENTES", "IN YOUR RECENT SONGS"), ("Buscar no Spotify", "Search Spotify"),
    ("Conecte sua conta do Spotify para pesquisar qualquer música, álbum ou playlist.", "Connect your Spotify account to search for any song, album or playlist."), ("Nada encontrado com esse nome. Confira se escreveu certo.", "Nothing found by that name. Check the spelling."),
    ("Tocar", "Play"), ("Nenhuma música nesta lista.", "No songs in this list."), ("Adicionada à fila", "Added to queue"), ("Colocar na fila", "Add to queue"), ("Aguardando autorização no navegador…", "Waiting for authorization in the browser…"),
    ("Cancelar", "Cancel"), ("Tentar de novo", "Try again"), ("Conectar", "Connect"), ("1 música", "1 song"), ("{} músicas", "{} songs"), ("Artista", "Artist"), ("Álbum · {}", "Album · {}"),
    // intro
    ("Bem-vindo ao Discko", "Welcome to Discko"), ("Sua sala de vinil para o que estiver tocando no computador.", "Your vinyl room for whatever is playing on your computer."), ("Acompanha seu player", "Follows your player"),
    ("Spotify, Spotifast ou qualquer app de música aberto", "Spotify, Spotifast or any open music app"), ("Temas e letra na parede", "Themes and lyrics on the wall"), ("Mude a luz da sala ou siga o ritmo do álbum", "Change the room's light or match the album's colors"),
    ("Biblioteca e fila na mão", "Library and queue at hand"), ("Troque de playlist sem sair da sala", "Switch playlists without leaving the room"), ("Começar", "Get started"), ("PASSO 1 DE 2", "STEP 1 OF 2"), ("Onde você ouve música?", "Where do you listen to music?"),
    ("Escolha o app que o Discko deve ouvir. Você pode trocar depois nos Ajustes.", "Choose the app Discko should follow. You can change it later in Settings."), ("Detecta automaticamente quem estiver tocando agora", "Detects whichever app is playing right now"),
    ("Nenhum app de música aberto no momento — o modo Automático pega assim que você der play.", "No music app is open right now. Automatic picks it up as soon as you press play."), ("Aberto agora", "Open now"), ("Voltar", "Back"), ("Continuar", "Continue"),
    ("CONECTAR SPOTIFY (OPCIONAL) · PASSO {} DE 3", "CONNECT SPOTIFY (OPTIONAL) · STEP {} OF 3"), ("Crie seu app no Spotify", "Create your Spotify app"),
    ("Conectar libera playlists, fila e busca na biblioteca. Cada pessoa cria seu próprio app gratuito no painel do Spotify (requer conta Premium).", "Connecting unlocks playlists, queue and search in the library. Everyone creates their own free app in the Spotify dashboard (requires a Premium account)."),
    ("Abrir painel do Spotify", "Open Spotify dashboard"), ("Já abri", "It's open"), ("Cole este endereço de retorno", "Paste this redirect address"), ("Clique em Create app, cole o endereço abaixo em Redirect URIs, marque Web API e salve.", "Click Create app, paste the address below under Redirect URIs, check Web API and save."),
    ("Copiado", "Copied"), ("Copiar", "Copy"), ("Já colei e salvei", "Pasted and saved"), ("Cole o Client ID", "Paste the Client ID"), ("Ele aparece na página do app que você acabou de criar. Não é senha — só identifica o app.", "It's on the page of the app you just created. It's not a password, it only identifies the app."),
    ("Cole aqui o Client ID (32 caracteres)", "Paste the Client ID here (32 characters)"), ("Abrindo navegador… conclua a autorização para continuar.", "Opening the browser… finish authorizing to continue."), ("Conta conectada com sucesso!", "Account connected!"),
    ("Entrar com o Spotify", "Log in with Spotify"), ("O Client ID precisa ter 32 letras e números.", "The Client ID must have 32 letters and numbers."), ("Pular por enquanto", "Skip for now"),
    // settings
    ("Ajustes", "Settings"), ("TEMA DA SALA", "ROOM THEME"), ("APP DE MÚSICA", "MUSIC APP"), ("Abra seu player de música para vê-lo listado aqui.", "Open your music player to see it listed here."), ("SALA E JANELA", "ROOM AND WINDOW"), ("Letra na parede", "Lyrics on the wall"),
    ("Clique num verso para pular até ele", "Click a line to jump to it"), ("Barra sempre visível", "Always show the bar"), ("Abrir em tela cheia", "Open in full screen"), ("Relógio de descanso", "Screen saver clock"), ("Manter a tela acesa", "Keep the screen on"), ("Em tela cheia, tocando e na tomada", "Full screen, playing and plugged in"), ("Com a música parada (0 = nunca)", "When the music is paused"),
    ("Testar", "Preview"), ("Nunca", "Never"), ("Monitor", "Display"), ("Monitor {}", "Display {}"), ("Próximo", "Next"), ("Monitor principal", "Main display"), ("CONTA DO SPOTIFY", "SPOTIFY ACCOUNT"), ("Conectada", "Connected"), ("Aguardando navegador…", "Waiting for the browser…"),
    ("Erro na conexão", "Connection error"), ("Desconectada", "Not connected"), ("Playlists, fila e busca liberadas", "Playlists, queue and search unlocked"), ("Para ver playlists, fila e buscar músicas", "To see playlists, the queue and search"), ("Sair", "Log out"),
    ("IDIOMA", "LANGUAGE"), ("GERAL", "GENERAL"), ("Tela de abertura", "Welcome screen"), ("Ver de novo", "Show again"),
    ("Atalhos: Espaço (tocar), ←/→ (faixa), ↑/↓ (volume), F/F11 (tela cheia), L (letra), Q (fila), Ctrl+K (busca), Ctrl+, (ajustes).", "Shortcuts: Space (play), ←/→ (track), ↑/↓ (volume), F/F11 (full screen), L (lyrics), Q (queue), Ctrl+K (search), Ctrl+, (settings)."),
    // wallpaper
    ("Papel de parede", "Wallpaper"), ("Papel de parede: atrás dos ícones", "Wallpaper: behind the icons"), ("Atrás dos ícones da área de trabalho", "Behind the desktop icons"), ("Sair do papel de parede", "Exit wallpaper"),
    ("Papel de parede só com música", "Wallpaper only with music"), ("Na pausa, volta o seu de sempre", "When paused, your own comes back"),
    ("Pausar", "Pause"), ("Próxima", "Next"), ("Anterior", "Previous"), ("Fechar o Discko", "Quit Discko"),
    ("Pra sair, use o ícone do Discko perto do relógio ou abra o Discko de novo", "To exit, use the Discko icon near the clock or open Discko again"),
    ("O Windows não deixou a sala virar papel de parede, então ela ficou na janela.", "Windows didn't let the room become the wallpaper, so it stayed in its window."),
    // notices
    ("Conecte de novo para ver suas playlists.", "Connect again to see your playlists."), ("O Spotify não devolveu suas playlists.", "Spotify didn't return your playlists."), ("Não dá para abrir isso aqui.", "This can't be opened here."),
    ("O Spotify não deixa ver as músicas desta playlist.", "Spotify doesn't allow seeing the songs of this playlist."), ("Não consegui buscar a letra.", "Couldn't get the lyrics."), ("Conecte sua conta do Spotify.", "Connect your Spotify account."),
    ("Sem resposta do Spotify. Confira a internet.", "No response from Spotify. Check your internet connection."), ("O Spotify pediu uma pausa. Tente de novo em alguns minutos.", "Spotify asked us to slow down. Try again in a few minutes."),
    ("O Spotify não aceitou a autorização. Conecte de novo.", "Spotify didn't accept the authorization. Connect again."), ("O Spotify recusou. Confira se sua conta está liberada no seu app do painel.", "Spotify refused. Check that your account is allowed in your dashboard app."),
    ("Não achei isso no Spotify.", "Couldn't find that on Spotify."), ("O Spotify não respondeu direito. Tente de novo.", "Spotify didn't respond properly. Try again."), ("O Spotify só deixa controlar a música em contas Premium.", "Spotify only allows playback control on Premium accounts."),
    ("Abra o Spotify e toque alguma coisa primeiro.", "Open Spotify and play something first."), ("O Client ID tem 32 letras e números. Confira se copiou inteiro.", "The Client ID has 32 letters and numbers. Check that you copied all of it."), ("Não consegui abrir a porta de resposta.", "Couldn't open the response port."),
    ("Não consegui gerar o pedido.", "Couldn't create the request."), ("Não consegui abrir o navegador.", "Couldn't open the browser."), ("Passou do tempo. Tente de novo.", "Timed out. Try again."), ("Tudo bem", "All good"), ("Nada foi conectado. Pode voltar pro Discko.", "Nothing was connected. You can go back to Discko."),
    ("Você não autorizou. É só tentar de novo quando quiser.", "You didn't authorize it. Try again whenever you like."), ("Conectado!", "Connected!"), ("Pode voltar pro Discko. Esta aba pode ser fechada.", "You can go back to Discko. This tab can be closed."), ("Não deu certo", "That didn't work"),
    ("Volte pro Discko e tente de novo.", "Go back to Discko and try again."), ("O Spotify recusou a conexão. Confira o Client ID e tente de novo.", "Spotify refused the connection. Check the Client ID and try again."), ("O Spotify recusou a conexão. Tente de novo.", "Spotify refused the connection. Try again."),
    ("Tentativa cancelada.", "Attempt canceled."), ("Não consegui guardar a autorização: vai pedir de novo ao reabrir.", "Couldn't save the authorization: it will ask again next time."), ("Não achei a autorização guardada. Conecte de novo.", "Couldn't find the saved authorization. Connect again."),
    ("A autorização venceu. Conecte de novo.", "The authorization expired. Connect again."), ("Navegador", "Browser"),
    // outside themes: menus & dialogs
    ("Criar tema", "Create Theme"), ("Abrir tema", "Open Theme"), ("Abrir pasta", "Open Folder"), ("Editar tema", "Edit Theme"), ("Editar uma cópia", "Edit a Copy"), ("Mover para o Lixo", "Move to Trash"),
    ("Feito por {}.", "Made by {}."), ("Tema “{}” instalado.", "Theme “{}” installed."),
    ("Mover o tema “{}” para o Lixo?", "Move the theme “{}” to the Trash?"),
    ("Escolha um arquivo .disckotheme ou a pasta de um tema.", "Choose a .disckotheme file or a theme folder."),
    ("Instalar o tema “{}”?", "Install the theme “{}”?"), ("Por {}", "By {}"), ("Sem autor", "No author"), ("Sem licença informada", "No license given"),
    ("Troca o tema “{}”, que você já tem.", "Replaces the theme “{}” you already have."), ("Instalar e usar", "Install and Use"), ("Abrir no editor", "Open in Editor"),
    ("Esse tema não pôde ser aberto", "This theme could not be opened"),
    // stock themes & pieces
    ("Casa na árvore", "Treehouse"), ("Nave", "Spaceship"),
    ("Luz", "Light"), ("Disco", "Record"), ("Braço", "Tonearm"), ("Capa", "Cover"), ("Prateleira", "Shelf"), ("Letra", "Lyrics"), ("Na frente", "In front"), ("Peças do tema", "Theme parts"),
    ("Arraste até a lâmpada.", "Drag it to the lamp."), ("Encaixe na borda do vinil.", "Fit it to the edge of the record."),
    ("Arraste até a base. O braço é do app.", "Drag it to the base. The app draws the arm."), ("Um canto em cada ponta.", "One handle on each corner."),
    ("Arraste todas. Com Shift, uma só.", "Drag them all. Hold Shift for just one."), ("Fica melhor numa parede lisa.", "Looks best on a plain wall."),
    ("Contorne o que passa na frente do disco ou da capa.", "Outline whatever sits in front of the record or cover."),
    // editor
    ("Editor de temas", "Theme Editor"), ("Nome da música", "Song title"), ("Álbum", "Album"), ("Deitada", "Wide"), ("Em pé", "Tall"),
    ("Notebook", "Laptop"), ("Licença: {}.", "License: {}."), ("Já existe um tema com este nome: ele será atualizado.", "A theme with this name already exists and will be updated."),
    ("Sua foto é mais larga que a tela do notebook. O app completa em cima e embaixo.", "Your photo is wider than a laptop screen. The app fills in the top and bottom."),
    ("Foto", "Photo"), ("Peças", "Parts"), ("Salvar", "Save"), ("Notebook 16:10", "Laptop 16:10"), ("Monitor 16:9", "Monitor 16:9"),
    ("Colar foto  Ctrl+V", "Paste Photo  Ctrl+V"), ("Arquivo", "File"), ("Criar com IA", "Make it with AI"), ("Capas na prateleira", "Covers on the shelf"),
    ("Copiar pedido", "Copy Prompt"), ("Copiar molde", "Copy Guide"), ("Salvar molde PNG", "Save Guide PNG"),
    ("Cole os dois na sua IA e traga a foto com Ctrl+V. As capas saem rosa de propósito: a cor mostra ao app onde fica cada peça.", "Paste both into your AI, then bring the photo back with Ctrl+V. The covers come out pink on purpose: the color shows the app where each part goes."),
    ("Partir de uma cena do Discko", "Start from a Discko scene"),
    ("Mostrar a foto inteira", "Show the Whole Photo"),
    ("Sua foto é mais larga que uma tela 16:10. O app completa em cima e embaixo.", "Your photo is wider than a 16:10 screen. The app fills in the top and bottom."),
    ("Sua ideia", "Your idea"), ("Um trem noturno na neve", "A night train in the snow"),
    ("Cole uma foto", "Paste a photo"), ("ou arraste para cá", "or drag it here"), ("Escolher arquivo", "Choose File"),
    ("Cor", "Color"), ("Cor da luz", "Light color"), ("Cor da letra", "Lyrics color"), ("Automática", "Automatic"), ("Outra cor", "Another color"),
    ("Dia", "Day"), ("Parado", "Still"), ("Folhas", "Leaves"), ("Gotas", "Raindrops"),
    ("Vinil da foto", "Photo’s record"), ("Vinil do app", "App’s record"), ("Base da foto", "Photo’s base"), ("Base do app", "App’s base"),
    ("Luz da foto na capa", "Photo’s light on the cover"), ("Luz da foto nas capas", "Photo’s light on the covers"),
    ("Capas", "Covers"), ("Flutuar de leve", "Float gently"), ("Desenhar contorno", "Draw Outline"), ("Apagar", "Clear"),
    ("Encaixar", "Fit"), ("Consertar com IA", "Fix with AI"), ("Tirar o braço da foto", "Remove the photo’s arm"),
    ("Nome do tema", "Theme name"), ("Seu nome ou apelido", "Your name or nickname"), ("Seu site (https://…)", "Your site (https://…)"),
    ("Mais detalhes", "More details"), ("Gerada por IA", "Made with AI"), ("Fotografia minha", "My own photograph"), ("Desenho", "Drawing"), ("Imagem 3D", "3D render"), ("Mistura", "Mixed"),
    ("Livre, sem crédito (CC0)", "Free, no credit (CC0)"), ("Livre, com crédito (CC BY)", "Free, with credit (CC BY)"),
    ("Com crédito, sem uso comercial (CC BY-NC)", "With credit, non-commercial (CC BY-NC)"), ("Só para mim", "Just for me"),
    ("Salvar e usar", "Save and Use"), ("Exportar", "Export"), ("Não salvar", "Don’t Save"), ("Salvar o tema antes de fechar?", "Save the theme before closing?"),
    ("Compartilhe só imagens que você pode usar.", "Only share images you have the right to use."),
    ("Tema salvo.", "Theme saved."), ("Exportado.", "Exported."), ("Copie uma imagem primeiro.", "Copy an image first."),
    ("Não consegui ler a área de transferência. Arraste a foto ou use Arquivo.", "Couldn’t read the clipboard. Drag the photo in or use File."),
    ("Não consegui copiar a imagem. Salve o molde como PNG.", "Couldn’t copy the image. Save the guide as PNG."),
    ("Pedido copiado.", "Prompt copied."), ("Molde copiado.", "Guide copied."), ("Molde salvo.", "Guide saved."),
    ("Pedido copiado. Cole na sua IA junto com a foto.", "Prompt copied. Paste it into your AI along with the photo."),
    ("Foto trocada.", "Photo replaced."), ("Tudo no lugar.", "Everything is in place."),
    ("Sem toca-discos na foto: o app pinta um.", "No turntable in the photo: the app paints one."),
    ("Encaixei o que achei. Confira.", "I fitted what I found. Take a look."),
    ("Já está encaixado.", "Already fitted."), ("Encaixado.", "Fitted."),
    ("Não achei a borda. Chegue mais perto e tente de novo.", "I couldn’t find the edge. Get closer and try again."),
    ("A pasta do tema mudou. Já estou mostrando a versão nova.", "The theme folder changed. This is the new version."),
    ("Escolha uma foto primeiro.", "Choose a photo first."), ("Dê um nome ao tema.", "Give the theme a name."),
    ("Essa foto é comprida demais. Use uma de até três vezes e meia.", "This photo is too long. Use one no more than three and a half times as long as it is wide."),
    ("A letra da música aparece aqui", "The lyrics appear here"), ("um verso de cada vez", "one line at a time"), ("na parede da sua sala", "on the wall of your room"),
    ("Menos", "Less"), ("Mais", "More"), ("Desfazer (Ctrl+Z)", "Undo (Ctrl+Z)"), ("Refazer (Ctrl+Shift+Z)", "Redo (Ctrl+Shift+Z)"), ("Voltar para a sala", "Back to the room"),
    // theme validation errors
    ("Não encontrei esse tema.", "Theme not found."), ("“{}” passa de {} MB.", "“{}” is over {} MB."),
    ("O tema tem um atalho no lugar de um arquivo (“{}”).", "The theme has a link in place of a file (“{}”)."),
    ("“{}” não é um arquivo comum.", "“{}” is not a regular file."),
    ("Falta o arquivo theme.json.", "The theme.json file is missing."), ("O theme.json não é um JSON válido.", "theme.json is not valid JSON."),
    ("Isto não é um tema do Discko (“format” deveria ser “{}”).", "This is not a Discko theme (“format” should be “{}”)."),
    ("Este tema foi feito para uma versão mais nova do Discko. Atualize o app.", "This theme was made for a newer version of Discko. Update the app."),
    ("“{}” só pode ter letras minúsculas, números e hífens, de 3 a 64.", "“{}” can only have lowercase letters, numbers and hyphens, from 3 to 64."),
    ("“{}” precisa ser um endereço https.", "“{}” must be an https address."),
    ("“{}” precisa ter {} itens.", "“{}” must have {} items."), ("“{}” aceita até {} itens.", "“{}” takes up to {} items."),
    ("O tema não tem nenhuma foto: falta “wide” ou “tall”.", "The theme has no photo: “wide” or “tall” is missing."),
    ("Falta a imagem “{}”.", "The image “{}” is missing."),
    ("A imagem “{}” tem {} por {}, e isso não combina com o “size” do tema.", "The image “{}” is {} by {}, which does not match the theme’s “size”."),
    ("Falta “{}” no theme.json.", "“{}” is missing from theme.json."), ("“{}” precisa ser um texto.", "“{}” must be text."),
    ("“{}” passa de {} letras.", "“{}” is over {} characters."), ("“{}” só aceita: {}.", "“{}” only accepts: {}."),
    ("“{}” está no formato errado.", "“{}” has the wrong format."), ("“{}” precisa ser true ou false.", "“{}” must be true or false."),
    ("“{}” precisa ser um número.", "“{}” must be a number."), ("“{}” precisa ficar entre {} e {}.", "“{}” must be between {} and {}."),
    ("“{}” precisa ser uma cor como #ffa145.", "“{}” must be a color like #ffa145."),
    ("“{}” não serve como nome de imagem: use letras minúsculas, números, - e _, com .jpg, .png ou .webp, sem pastas nem endereços.", "“{}” can’t be an image name: use lowercase letters, numbers, - and _, ending in .jpg, .png or .webp, with no folders or web addresses."),
    ("“{}” não tem o formato de uma foto {}.", "“{}” is not the shape of a {} photo."), ("em pé", "tall"), ("deitada", "wide"),
    ("“{}” fica fora da foto.", "“{}” is outside the photo."), ("“{}” é pequeno demais ou fica fora da foto.", "“{}” is too small or outside the photo."),
    ("“{}” precisa ter de 3 a 300 pontos.", "“{}” must have 3 to 300 points."),
    ("Os cantos de “{}” precisam formar um quadro, nesta ordem: em cima à esquerda, em cima à direita, embaixo à direita, embaixo à esquerda.", "The corners of “{}” must form a frame, in this order: top left, top right, bottom right, bottom left."),
    ("O disco (“{}”) está pequeno, grande ou torto demais para esta foto.", "The record (“{}”) is too small, too big or too skewed for this photo."),
    ("O braço (“{}”) está perto ou longe demais do disco: ele não alcançaria a música.", "The tonearm (“{}”) is too close to the record or too far from it: it could not reach the groove."),
    ("“{}” não é uma imagem JPG, PNG ou WebP.", "“{}” is not a JPG, PNG or WebP image."),
    ("“{}” é uma animação. O tema precisa de uma imagem parada.", "“{}” is animated. The theme needs a still image."),
    ("“{}” está corrompido.", "“{}” is damaged."),
    ("“{}” é grande demais: {} por {} pixels. O limite é {} milhões de pixels.", "“{}” is too big: {} by {} pixels. The limit is {} million pixels."),
    ("“{}” é pequena demais: {} por {} pixels. O lado menor precisa de pelo menos 480.", "“{}” is too small: {} by {} pixels. The shorter side needs at least 480."),
    ("“{}” precisa ter fundo transparente: só o que fica na frente aparece pintado.", "“{}” needs a transparent background: only what sits in front should be painted."),
    ("A foto", "The photo"), ("Não consegui abrir essa imagem.", "I couldn’t open this image."),
    ("Essa imagem é grande demais.", "This image is too big."), ("Não consegui gravar a imagem.", "I couldn’t save the image."),
    ("O arquivo do tema está corrompido ou não é um tema do Discko.", "The theme file is damaged or is not a Discko theme."),
    ("O arquivo do tema passa de {} MB.", "The theme file is over {} MB."),
    ("O tema tem arquivos demais ({}). O limite é {}.", "The theme has too many files ({}). The limit is {}."),
    ("O tema tenta gravar fora da pasta dele (“{}”).", "The theme tries to write outside its folder (“{}”)."),
    ("O arquivo do tema usa senha ou uma compressão que o Discko não lê.", "The theme file uses a password or a compression Discko can’t read."),
    ("O tema aberto passa de {} MB.", "The unpacked theme is over {} MB."),
    ("O tema tem dois arquivos com o mesmo nome (“{}”).", "The theme has two files with the same name (“{}”)."),
];

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn table_has_no_duplicates_and_keeps_placeholders() {
        for (i, (pt, en)) in TABLE.iter().enumerate() {
            assert!(TABLE[..i].iter().all(|x| x.0 != *pt), "repetido: {pt}");
            assert_eq!(pt.matches("{}").count(), en.matches("{}").count(), "{pt}");
        }
        assert_eq!(lookup("Ajustes"), Some("Settings"));
        assert_eq!(lookup("Nome de uma música"), None);
    }
}
