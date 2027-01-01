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
