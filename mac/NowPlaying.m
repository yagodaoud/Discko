// Bridge to macOS's MediaRemote, loaded through /usr/bin/perl.
// Since macOS 15.4, mediaremoted only answers binaries signed by Apple;
// loading a small dylib through /usr/bin/perl (technique from ungive/mediaremote-adapter,
// BSD 3-Clause license) works from macOS 14 to 27 without asking the user for anything.
#import <CommonCrypto/CommonDigest.h>
#import <Foundation/Foundation.h>
#import <ImageIO/ImageIO.h>
#import <dlfcn.h>
#import <objc/message.h>
#import <objc/runtime.h>
#import <stdio.h>
#import <stdlib.h>
#import <string.h>

typedef void (*GetClientsFn)(dispatch_queue_t, void (^)(CFArrayRef));
typedef void (*GetClientFn)(dispatch_queue_t, void (^)(id));
typedef void (*GetInfoFn)(dispatch_queue_t, void (^)(CFDictionaryRef));
typedef void (*GetPlayingFn)(dispatch_queue_t, void (^)(Boolean));
typedef void (*GetCmdsFn)(dispatch_queue_t, void (^)(CFArrayRef));
typedef Boolean (*SendCmdFn)(unsigned int, CFDictionaryRef);
typedef void (*SetElapsedFn)(double);
typedef CFStringRef (*ClientStrFn)(id);
typedef int (*ClientPidFn)(id);

static void *mr = NULL;
static GetClientsFn fnClients;
static GetClientFn fnClient;
static GetInfoFn fnInfo;
static GetPlayingFn fnPlaying;
static GetCmdsFn fnCmds;
static SendCmdFn fnSend;
static SetElapsedFn fnElapsed;
static ClientStrFn fnBundle;
static ClientStrFn fnDisplay;
static ClientStrFn fnParent;
static ClientPidFn fnPid;
static Class clsReq, clsPath, clsOrigin;
static NSString *artDir = nil;

static void initMR(void) {
    if (mr) return;
    mr = dlopen("/System/Library/PrivateFrameworks/MediaRemote.framework/MediaRemote", RTLD_LAZY);
    if (!mr) return;
    fnClients = (GetClientsFn)dlsym(mr, "MRMediaRemoteGetNowPlayingClients");
    fnClient = (GetClientFn)dlsym(mr, "MRMediaRemoteGetNowPlayingClient");
    fnInfo = (GetInfoFn)dlsym(mr, "MRMediaRemoteGetNowPlayingInfo");
    fnPlaying = (GetPlayingFn)dlsym(mr, "MRMediaRemoteGetNowPlayingApplicationIsPlaying");
    fnCmds = (GetCmdsFn)dlsym(mr, "MRMediaRemoteGetSupportedCommands");
    fnSend = (SendCmdFn)dlsym(mr, "MRMediaRemoteSendCommand");
    fnElapsed = (SetElapsedFn)dlsym(mr, "MRMediaRemoteSetElapsedTime");
    fnBundle = (ClientStrFn)dlsym(mr, "MRNowPlayingClientGetBundleIdentifier");
    fnParent = (ClientStrFn)dlsym(mr, "MRNowPlayingClientGetParentAppBundleIdentifier");
    fnDisplay = (ClientStrFn)dlsym(mr, "MRNowPlayingClientGetDisplayName");
    fnPid = (ClientPidFn)dlsym(mr, "MRNowPlayingClientGetProcessIdentifier");
    clsReq = NSClassFromString(@"MRNowPlayingRequest");
    clsPath = NSClassFromString(@"MRPlayerPath");
    clsOrigin = NSClassFromString(@"MROrigin");
    const char *env = getenv("DISCKO_ART_DIR");
    if (env && env[0]) {
        artDir = [NSString stringWithUTF8String:env];
        [[NSFileManager defaultManager] createDirectoryAtPath:artDir withIntermediateDirectories:YES attributes:nil error:nil];
    }
}

/// The app that owns the media. Safari plays in a process of its own (com.apple.WebKit.GPU): there the parent app counts.
static NSString *bundleOf(id client) {
    NSString *b = (__bridge NSString *)fnBundle(client) ?: @"";
    if (fnParent && [b hasPrefix:@"com.apple.WebKit"]) {
        NSString *parent = (__bridge NSString *)fnParent(client);
        if (parent.length) return parent;
    }
    return b;
}

/// Only queries clients that may be YouTube Music (browsers and dedicated web/desktop apps).
static BOOL isCandidateBundle(NSString *bundle) {
    if (!bundle.length) return NO;
    NSString *low = bundle.lowercaseString;
    if ([low containsString:@"cinhimbnkkaeohfg"] || [low containsString:@"youtube-music"] ||
        [low containsString:@"ytmdesktop"] || [low containsString:@"pear-desktop"] ||
        [low hasPrefix:@"com.apple.safari.webapp."]) {
        return YES;
    }
    static NSArray<NSString *> *prefixes = nil;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        prefixes = @[
            @"app.zen-browser.", @"org.mozilla.firefox", @"org.mozilla.nightly",
            @"io.gitlab.librewolf", @"one.ablaze.floorp", @"com.google.chrome",
            @"org.chromium.chromium", @"com.microsoft.edgemac", @"com.brave.browser",
            @"company.thebrowser.browser", @"com.apple.safari", @"com.vivaldi.vivaldi",
            @"com.operasoftware.opera", @"com.kagi.kagimacos"
        ];
    });
    for (NSString *p in prefixes) {
        if ([low isEqualToString:p] || [low hasPrefix:p]) return YES;
    }
    return NO;
}

static id localOrigin(void) {
    SEL s = sel_registerName("localOrigin");
    if (clsOrigin && [clsOrigin respondsToSelector:s]) {
        return ((id (*)(id, SEL))objc_msgSend)(clsOrigin, s);
    }
    return nil;
}

static id makeRequest(id origin, id client) {
    SEL sPath = sel_registerName("initWithOrigin:client:player:");
    SEL sReq = sel_registerName("initWithPlayerPath:");
    if (!origin || !client || !clsPath || !clsReq) return nil;
    if (![clsPath instancesRespondToSelector:sPath] || ![clsReq instancesRespondToSelector:sReq]) return nil;
    id path = ((id (*)(id, SEL, id, id, id))objc_msgSend)([clsPath alloc], sPath, origin, client, nil);
    if (!path) return nil;
    return ((id (*)(id, SEL, id))objc_msgSend)([clsReq alloc], sReq, path);
}

static NSArray *enabledCommands(NSArray *raw) {
    NSMutableArray *out = [NSMutableArray array];
    SEL sCmd = sel_registerName("command");
    SEL sEn = sel_registerName("isEnabled");
    for (id ci in raw) {
        if ([ci respondsToSelector:sCmd] && [ci respondsToSelector:sEn]) {
            BOOL en = ((BOOL (*)(id, SEL))objc_msgSend)(ci, sEn);
            if (en) {
                unsigned int c = ((unsigned int (*)(id, SEL))objc_msgSend)(ci, sCmd);
                [out addObject:@(c)];
            }
        }
    }
    return out;
}

static NSDictionary *packClient(NSString *bundle, NSString *name, int pid, BOOL playing, NSDictionary *info, NSArray *cmds) {
    NSMutableDictionary *row = [NSMutableDictionary dictionary];
    row[@"bundle"] = bundle ?: @"";
    row[@"name"] = name ?: @"";
    row[@"pid"] = @(pid);
    row[@"playing"] = @(playing);
    if ([info isKindOfClass:[NSDictionary class]]) {
        id v;
        if ([(v = info[@"kMRMediaRemoteNowPlayingInfoTitle"]) isKindOfClass:[NSString class]]) row[@"title"] = v;
        if ([(v = info[@"kMRMediaRemoteNowPlayingInfoArtist"]) isKindOfClass:[NSString class]]) row[@"artist"] = v;
        if ([(v = info[@"kMRMediaRemoteNowPlayingInfoAlbum"]) isKindOfClass:[NSString class]]) row[@"album"] = v;
        if ([(v = info[@"kMRMediaRemoteNowPlayingInfoDuration"]) isKindOfClass:[NSNumber class]]) row[@"duration"] = v;
        if ([(v = info[@"kMRMediaRemoteNowPlayingInfoElapsedTime"]) isKindOfClass:[NSNumber class]]) row[@"elapsed"] = v;
        if ([(v = info[@"kMRMediaRemoteNowPlayingInfoPlaybackRate"]) isKindOfClass:[NSNumber class]]) row[@"rate"] = v;
        if ([(v = info[@"kMRMediaRemoteNowPlayingInfoTimestamp"]) isKindOfClass:[NSDate class]]) row[@"timestamp"] = @([(NSDate *)v timeIntervalSince1970]);
        if ([(v = info[@"kMRMediaRemoteNowPlayingInfoMediaType"]) isKindOfClass:[NSString class]]) row[@"mediaType"] = v;
        if ([(v = info[@"kMRMediaRemoteNowPlayingInfoArtworkIdentifier"]) isKindOfClass:[NSString class]]) row[@"artId"] = v;
    }
    row[@"commands"] = enabledCommands(cmds);
    return row;
}

static void emitJSON(NSDictionary *obj) {
    NSData *d = [NSJSONSerialization dataWithJSONObject:obj options:0 error:nil];
    if (d) {
        fwrite(d.bytes, 1, d.length, stdout);
        fputc('\n', stdout);
    } else {
        fputs("{}\n", stdout);
    }
    fflush(stdout);
}

static NSArray *listClients(dispatch_queue_t q) {
    if (!fnClients) return @[];
    dispatch_semaphore_t sem = dispatch_semaphore_create(0);
    __block NSArray *clients = @[];
    fnClients(q, ^(CFArrayRef arr) {
        if (arr) clients = [(__bridge NSArray *)arr copy];
        dispatch_semaphore_signal(sem);
    });
    dispatch_semaphore_wait(sem, dispatch_time(DISPATCH_TIME_NOW, 1500 * NSEC_PER_MSEC));
    return clients;
}

static id findClient(NSArray *clients, int wantPid, NSString *wantBundle) {
    id chosen = nil;
    for (id c in clients) {
        int p = fnPid ? fnPid(c) : 0;
        NSString *b = fnBundle ? (bundleOf(c)) : @"";
        if (wantPid > 0 && p == wantPid) return c;
        if (!chosen && wantBundle.length > 0 && [b isEqualToString:wantBundle]) chosen = c;
    }
    return chosen;
}

static void handleRead(void) {
    if (!mr) { emitJSON(@{ @"clients": @[] }); return; }
    dispatch_queue_t q = dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0);
    id origin = localOrigin();
    NSMutableArray *rows = [NSMutableArray array];

    SEL sInfo = sel_registerName("requestNowPlayingInfoOnQueue:completion:");
    SEL sPlay = sel_registerName("requestIsPlayingOnQueue:completion:");
    SEL sCmds = sel_registerName("requestSupportedCommandsOnQueue:completion:");

    if (fnClients && fnBundle && fnPid && origin && clsPath && clsReq) {
        NSArray *clients = listClients(q);
        for (id client in clients) {
            NSString *bundle = bundleOf(client);
            if (!isCandidateBundle(bundle)) continue;
            NSString *name = fnDisplay ? ((__bridge NSString *)fnDisplay(client) ?: @"") : @"";
            int pid = fnPid(client);
            id req = makeRequest(origin, client);
            if (!req) continue;

            __block NSDictionary *info = nil;
            if ([req respondsToSelector:sInfo]) {
                dispatch_semaphore_t s1 = dispatch_semaphore_create(0);
                ((void (*)(id, SEL, dispatch_queue_t, void (^)(NSDictionary *)))objc_msgSend)(req, sInfo, q, ^(NSDictionary *d) {
                    info = [d copy];
                    dispatch_semaphore_signal(s1);
                });
                dispatch_semaphore_wait(s1, dispatch_time(DISPATCH_TIME_NOW, 1200 * NSEC_PER_MSEC));
            }

            __block BOOL playing = NO;
            if ([req respondsToSelector:sPlay]) {
                dispatch_semaphore_t s2 = dispatch_semaphore_create(0);
                ((void (*)(id, SEL, dispatch_queue_t, void (^)(BOOL)))objc_msgSend)(req, sPlay, q, ^(BOOL p) {
                    playing = p;
                    dispatch_semaphore_signal(s2);
                });
                dispatch_semaphore_wait(s2, dispatch_time(DISPATCH_TIME_NOW, 1200 * NSEC_PER_MSEC));
            }

            __block NSArray *cmds = nil;
            if ([req respondsToSelector:sCmds]) {
                dispatch_semaphore_t s3 = dispatch_semaphore_create(0);
                ((void (*)(id, SEL, dispatch_queue_t, void (^)(NSArray *)))objc_msgSend)(req, sCmds, q, ^(NSArray *a) {
                    cmds = [a copy];
                    dispatch_semaphore_signal(s3);
                });
                dispatch_semaphore_wait(s3, dispatch_time(DISPATCH_TIME_NOW, 1200 * NSEC_PER_MSEC));
            }

            [rows addObject:packClient(bundle, name, pid, playing, info, cmds)];
        }
    } else if (fnInfo && fnClient && fnBundle) {
        // fallback in case MRNowPlayingRequest doesn't exist
        dispatch_semaphore_t s0 = dispatch_semaphore_create(0);
        __block id client = nil;
        fnClient(q, ^(id c) { client = c; dispatch_semaphore_signal(s0); });
        dispatch_semaphore_wait(s0, dispatch_time(DISPATCH_TIME_NOW, 1200 * NSEC_PER_MSEC));
        if (client) {
            NSString *bundle = bundleOf(client);
            if (isCandidateBundle(bundle)) {
                __block NSDictionary *info = nil;
                dispatch_semaphore_t s1 = dispatch_semaphore_create(0);
                fnInfo(q, ^(CFDictionaryRef d) { info = [(__bridge NSDictionary *)d copy]; dispatch_semaphore_signal(s1); });
                dispatch_semaphore_wait(s1, dispatch_time(DISPATCH_TIME_NOW, 1200 * NSEC_PER_MSEC));

                __block BOOL playing = NO;
                if (fnPlaying) {
                    dispatch_semaphore_t s2 = dispatch_semaphore_create(0);
                    fnPlaying(q, ^(Boolean p) { playing = p; dispatch_semaphore_signal(s2); });
                    dispatch_semaphore_wait(s2, dispatch_time(DISPATCH_TIME_NOW, 1200 * NSEC_PER_MSEC));
                }

                __block NSArray *cmds = nil;
                if (fnCmds) {
                    dispatch_semaphore_t s3 = dispatch_semaphore_create(0);
                    fnCmds(q, ^(CFArrayRef a) { cmds = [(__bridge NSArray *)a copy]; dispatch_semaphore_signal(s3); });
                    dispatch_semaphore_wait(s3, dispatch_time(DISPATCH_TIME_NOW, 1200 * NSEC_PER_MSEC));
                }

                NSString *name = fnDisplay ? ((__bridge NSString *)fnDisplay(client) ?: @"") : @"";
                int pid = fnPid ? fnPid(client) : 0;
                [rows addObject:packClient(bundle, name, pid, playing, info, cmds)];
            }
        }
    }
    emitJSON(@{ @"clients": rows });
}

static NSData *extractArtworkData(id obj) {
    if (!obj) return nil;
    if ([obj isKindOfClass:[NSData class]]) return (NSData *)obj;
    for (NSString *k in @[@"imageData", @"data", @"artworkData"]) {
        SEL s = NSSelectorFromString(k);
        if ([obj respondsToSelector:s]) {
            id v = ((id (*)(id, SEL))objc_msgSend)(obj, s);
            if ([v isKindOfClass:[NSData class]] && [(NSData *)v length] > 0) return (NSData *)v;
        }
    }
    return nil;
}

/// Fetches the real cover of a candidate client. Only writes to disk when accepted:
/// mode 1 = dedicated app (always accepted), mode 2 = browser (only written if the cover is square, 1:1 ±15%).
static void handleArt(int wantPid, NSString *wantBundle, int mode) {
    if (!mr || !isCandidateBundle(wantBundle)) {
        emitJSON(@{ @"artW": @0, @"artH": @0, @"artFile": @"" });
        return;
    }
    dispatch_queue_t q = dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0);
    id origin = localOrigin();
    __block NSData *data = nil;

    SEL sArt = sel_registerName("requestNowPlayingItemArtworkOnQueue:completion:");
    if (fnClients && fnBundle && fnPid && origin && clsPath && clsReq) {
        id chosen = findClient(listClients(q), wantPid, wantBundle);
        id req = chosen ? makeRequest(origin, chosen) : nil;
        if (req && [req respondsToSelector:sArt]) {
            dispatch_semaphore_t sem = dispatch_semaphore_create(0);
            ((void (*)(id, SEL, dispatch_queue_t, void (^)(id, NSError *)))objc_msgSend)(req, sArt, q, ^(id artObj, NSError *err) {
                (void)err;
                data = extractArtworkData(artObj);
                dispatch_semaphore_signal(sem);
            });
            dispatch_semaphore_wait(sem, dispatch_time(DISPATCH_TIME_NOW, 2000 * NSEC_PER_MSEC));
        }
    } else if (fnClient && fnInfo && fnBundle) {
        dispatch_semaphore_t s0 = dispatch_semaphore_create(0);
        __block id active = nil;
        fnClient(q, ^(id c) { active = c; dispatch_semaphore_signal(s0); });
        dispatch_semaphore_wait(s0, dispatch_time(DISPATCH_TIME_NOW, 1200 * NSEC_PER_MSEC));
        if (active) {
            NSString *b = bundleOf(active);
            int p = fnPid ? fnPid(active) : 0;
            if ((wantPid > 0 && p == wantPid) || [b isEqualToString:wantBundle]) {
                dispatch_semaphore_t s1 = dispatch_semaphore_create(0);
                fnInfo(q, ^(CFDictionaryRef d) {
                    NSDictionary *dict = (__bridge NSDictionary *)d;
                    id raw = dict[@"kMRMediaRemoteNowPlayingInfoArtworkData"];
                    if ([raw isKindOfClass:[NSData class]]) data = [raw copy];
                    dispatch_semaphore_signal(s1);
                });
                dispatch_semaphore_wait(s1, dispatch_time(DISPATCH_TIME_NOW, 1200 * NSEC_PER_MSEC));
            }
        }
    }

    int w = 0, h = 0;
    if (data.length > 0) {
        CGImageSourceRef src = CGImageSourceCreateWithData((__bridge CFDataRef)data, NULL);
        if (src) {
            NSDictionary *props = (__bridge_transfer NSDictionary *)CGImageSourceCopyPropertiesAtIndex(src, 0, NULL);
            if (props) {
                w = [props[(__bridge id)kCGImagePropertyPixelWidth] intValue];
                h = [props[(__bridge id)kCGImagePropertyPixelHeight] intValue];
            }
            CFRelease(src);
        }
    }

    int lo = w < h ? w : h, hi = w > h ? w : h;
    BOOL square = w > 0 && h > 0 && (long)lo * 100 >= (long)hi * 85;
    BOOL shouldSave = data.length > 0 && w > 0 && h > 0 && artDir.length > 0 && (mode == 1 || (mode == 2 && square));
    NSString *path = @"";
    if (shouldSave) {
        unsigned char hash[CC_SHA256_DIGEST_LENGTH];
        CC_SHA256(data.bytes, (CC_LONG)data.length, hash);
        NSMutableString *hex = [NSMutableString stringWithCapacity:20];
        for (int i = 0; i < 10; i++) [hex appendFormat:@"%02x", hash[i]];
        NSString *file = [artDir stringByAppendingPathComponent:[NSString stringWithFormat:@"yt-%@", hex]];
        if (![[NSFileManager defaultManager] fileExistsAtPath:file]) {
            [data writeToFile:file atomically:YES];
        }
        path = file;
    }
    emitJSON(@{ @"artW": @(w), @"artH": @(h), @"artFile": path });
}

static void handleCmd(int wantPid, NSString *wantBundle, unsigned int cmd, BOOL hasArg, double argVal) {
    if (!mr) { emitJSON(@{ @"ok": @NO }); return; }
    dispatch_queue_t q = dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0);
    id origin = localOrigin();
    NSDictionary *opts = hasArg ? @{ @"kMRMediaRemoteOptionPlaybackPosition": @(argVal) } : nil;

    SEL sSend = sel_registerName("sendCommand:options:queue:completion:");
    if (fnClients && fnBundle && fnPid && origin && clsPath && clsReq) {
        id chosen = findClient(listClients(q), wantPid, wantBundle);
        id req = chosen ? makeRequest(origin, chosen) : nil;
        if (req && [req respondsToSelector:sSend]) {
            dispatch_semaphore_t sem = dispatch_semaphore_create(0);
            ((void (*)(id, SEL, unsigned int, NSDictionary *, dispatch_queue_t, void (^)(NSError *)))objc_msgSend)(
                req, sSend, cmd, opts, q, ^(NSError *err) {
                    (void)err;
                    dispatch_semaphore_signal(sem);
                });
            dispatch_semaphore_wait(sem, dispatch_time(DISPATCH_TIME_NOW, 1500 * NSEC_PER_MSEC));
            emitJSON(@{ @"ok": @YES });
            return;
        }
    }
    // fallback: only sends globally if the active client is the same
    if (fnClient && fnBundle && fnSend) {
        dispatch_semaphore_t s0 = dispatch_semaphore_create(0);
        __block id active = nil;
        fnClient(q, ^(id c) { active = c; dispatch_semaphore_signal(s0); });
        dispatch_semaphore_wait(s0, dispatch_time(DISPATCH_TIME_NOW, 1200 * NSEC_PER_MSEC));
        if (active) {
            NSString *b = bundleOf(active);
            int p = fnPid ? fnPid(active) : 0;
            if ((wantPid > 0 && p == wantPid) || (wantBundle.length > 0 && [b isEqualToString:wantBundle])) {
                if (cmd == 24 && hasArg && fnElapsed) {
                    fnElapsed(argVal);
                } else {
                    fnSend(cmd, (__bridge CFDictionaryRef)opts);
                }
                emitJSON(@{ @"ok": @YES });
                return;
            }
        }
    }
    emitJSON(@{ @"ok": @NO });
}

void np_serve(void *a, void *b) {
    (void)a; (void)b;
    setvbuf(stdout, NULL, _IOLBF, 0);
    initMR();
    char line[1024];
    while (fgets(line, sizeof(line), stdin)) {
        @autoreleasepool {
            size_t n = strlen(line);
            while (n > 0 && (line[n - 1] == '\n' || line[n - 1] == '\r')) line[--n] = 0;
            if (strcmp(line, "read") == 0) {
                handleRead();
            } else if (strcmp(line, "quit") == 0) {
                break;
            } else if (strncmp(line, "art ", 4) == 0) {
                int pid = 0, mode = 2;
                char bundle[256] = {0};
                if (sscanf(line + 4, "%d %255s %d", &pid, bundle, &mode) >= 2) {
                    handleArt(pid, [NSString stringWithUTF8String:bundle], mode);
                } else {
                    emitJSON(@{ @"artW": @0, @"artH": @0, @"artFile": @"" });
                }
            } else if (strncmp(line, "cmd ", 4) == 0) {
                int pid = 0;
                unsigned int cmd = 0;
                double arg = 0;
                char bundle[256] = {0};
                int got = sscanf(line + 4, "%d %255s %u %lf", &pid, bundle, &cmd, &arg);
                if (got >= 3) {
                    handleCmd(pid, [NSString stringWithUTF8String:bundle], cmd, got >= 4, arg);
                } else {
                    emitJSON(@{ @"ok": @NO });
                }
            }
        }
    }
}
