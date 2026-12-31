// Ponte para o MediaRemote do macOS, carregada via /usr/bin/perl.
// Desde o macOS 15.4 o mediaremoted só responde a binários assinados pela Apple;
// carregar uma dylib pequena pelo /usr/bin/perl (técnica do ungive/mediaremote-adapter,
// licença BSD 3-Clause) funciona do macOS 14 ao 27 sem pedir nada ao usuário.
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

static id localOrigin(void) {
    if (clsOrigin && [clsOrigin respondsToSelector:sel_registerName("localOrigin")]) {
        return ((id (*)(id, SEL))objc_msgSend)(clsOrigin, sel_registerName("localOrigin"));
    }
    return nil;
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

static void saveArt(NSData *data, NSMutableDictionary *row) {
    if (![data isKindOfClass:[NSData class]] || data.length == 0) return;
    CGImageSourceRef src = CGImageSourceCreateWithData((__bridge CFDataRef)data, NULL);
    if (src) {
        NSDictionary *p = (__bridge_transfer NSDictionary *)CGImageSourceCopyPropertiesAtIndex(src, 0, NULL);
        if (p) {
            NSNumber *w = p[(__bridge id)kCGImagePropertyPixelWidth];
            NSNumber *h = p[(__bridge id)kCGImagePropertyPixelHeight];
            if (w) row[@"artW"] = w;
            if (h) row[@"artH"] = h;
        }
        CFRelease(src);
    }
    if (!artDir) return;
    unsigned char hash[CC_SHA256_DIGEST_LENGTH];
    CC_SHA256(data.bytes, (CC_LONG)data.length, hash);
    NSMutableString *hex = [NSMutableString stringWithCapacity:20];
    for (int i = 0; i < 10; i++) [hex appendFormat:@"%02x", hash[i]];
    NSString *path = [artDir stringByAppendingPathComponent:[NSString stringWithFormat:@"yt-%@", hex]];
    if (![[NSFileManager defaultManager] fileExistsAtPath:path]) {
        [data writeToFile:path atomically:YES];
    }
    row[@"artFile"] = path;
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
        saveArt(info[@"kMRMediaRemoteNowPlayingInfoArtworkData"], row);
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

static void handleRead(void) {
    if (!mr) { emitJSON(@{ @"clients": @[] }); return; }
    dispatch_queue_t q = dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0);
    id origin = localOrigin();
    NSMutableArray *rows = [NSMutableArray array];

    if (fnClients && fnBundle && fnPid && clsReq && clsPath && origin) {
        NSArray *clients = listClients(q);
        for (id client in clients) {
            NSString *bundle = fnBundle ? (__bridge NSString *)fnBundle(client) : @"";
            NSString *name = fnDisplay ? (__bridge NSString *)fnDisplay(client) : @"";
            int pid = fnPid ? fnPid(client) : 0;
            id path = ((id (*)(id, SEL, id, id, id))objc_msgSend)([clsPath alloc], sel_registerName("initWithOrigin:client:player:"), origin, client, nil);
            id req = ((id (*)(id, SEL, id))objc_msgSend)([clsReq alloc], sel_registerName("initWithPlayerPath:"), path);

            dispatch_semaphore_t sem = dispatch_semaphore_create(0);
            __block NSDictionary *info = nil;
            ((void (*)(id, SEL, dispatch_queue_t, void (^)(NSDictionary *)))objc_msgSend)(req, sel_registerName("requestNowPlayingInfoOnQueue:completion:"), q, ^(NSDictionary *d) {
                info = d;
                dispatch_semaphore_signal(sem);
            });
            dispatch_semaphore_wait(sem, dispatch_time(DISPATCH_TIME_NOW, 1200 * NSEC_PER_MSEC));

            __block BOOL playing = NO;
            ((void (*)(id, SEL, dispatch_queue_t, void (^)(BOOL)))objc_msgSend)(req, sel_registerName("requestIsPlayingOnQueue:completion:"), q, ^(BOOL p) {
                playing = p;
                dispatch_semaphore_signal(sem);
            });
            dispatch_semaphore_wait(sem, dispatch_time(DISPATCH_TIME_NOW, 1200 * NSEC_PER_MSEC));

            __block NSArray *cmds = nil;
            ((void (*)(id, SEL, dispatch_queue_t, void (^)(NSArray *)))objc_msgSend)(req, sel_registerName("requestSupportedCommandsOnQueue:completion:"), q, ^(NSArray *a) {
                cmds = a;
                dispatch_semaphore_signal(sem);
            });
            dispatch_semaphore_wait(sem, dispatch_time(DISPATCH_TIME_NOW, 1200 * NSEC_PER_MSEC));

            [rows addObject:packClient(bundle, name, pid, playing, info, cmds)];
        }
    } else if (fnInfo && fnClient && fnBundle) {
        // reserva caso MRNowPlayingRequest não exista
        dispatch_semaphore_t sem = dispatch_semaphore_create(0);
        __block id client = nil;
        fnClient(q, ^(id c) { client = c; dispatch_semaphore_signal(sem); });
        dispatch_semaphore_wait(sem, dispatch_time(DISPATCH_TIME_NOW, 1200 * NSEC_PER_MSEC));
        if (client) {
            __block NSDictionary *info = nil;
            fnInfo(q, ^(CFDictionaryRef d) { info = [(__bridge NSDictionary *)d copy]; dispatch_semaphore_signal(sem); });
            dispatch_semaphore_wait(sem, dispatch_time(DISPATCH_TIME_NOW, 1200 * NSEC_PER_MSEC));
            __block BOOL playing = NO;
            if (fnPlaying) {
                fnPlaying(q, ^(Boolean p) { playing = p; dispatch_semaphore_signal(sem); });
                dispatch_semaphore_wait(sem, dispatch_time(DISPATCH_TIME_NOW, 1200 * NSEC_PER_MSEC));
            }
            __block NSArray *cmds = nil;
            if (fnCmds) {
                fnCmds(q, ^(CFArrayRef a) { cmds = [(__bridge NSArray *)a copy]; dispatch_semaphore_signal(sem); });
                dispatch_semaphore_wait(sem, dispatch_time(DISPATCH_TIME_NOW, 1200 * NSEC_PER_MSEC));
            }
            NSString *bundle = (__bridge NSString *)fnBundle(client);
            NSString *name = fnDisplay ? (__bridge NSString *)fnDisplay(client) : @"";
            int pid = fnPid ? fnPid(client) : 0;
            [rows addObject:packClient(bundle, name, pid, playing, info, cmds)];
        }
    }
    emitJSON(@{ @"clients": rows });
}

static void handleCmd(int wantPid, NSString *wantBundle, unsigned int cmd, BOOL hasArg, double argVal) {
    if (!mr) { emitJSON(@{ @"ok": @NO }); return; }
    dispatch_queue_t q = dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0);
    id origin = localOrigin();
    NSDictionary *opts = hasArg ? @{ @"kMRMediaRemoteOptionPlaybackPosition": @(argVal) } : nil;

    if (fnClients && fnBundle && fnPid && clsReq && clsPath && origin) {
        NSArray *clients = listClients(q);
        id chosen = nil;
        for (id c in clients) {
            int p = fnPid(c);
            NSString *b = (__bridge NSString *)fnBundle(c) ?: @"";
            if (wantPid > 0 && p == wantPid) { chosen = c; break; }
            if (!chosen && wantBundle.length > 0 && [b isEqualToString:wantBundle]) chosen = c;
        }
        if (chosen) {
            id path = ((id (*)(id, SEL, id, id, id))objc_msgSend)([clsPath alloc], sel_registerName("initWithOrigin:client:player:"), origin, chosen, nil);
            id req = ((id (*)(id, SEL, id))objc_msgSend)([clsReq alloc], sel_registerName("initWithPlayerPath:"), path);
            dispatch_semaphore_t sem = dispatch_semaphore_create(0);
            __block BOOL ok = NO;
            ((void (*)(id, SEL, unsigned int, NSDictionary *, dispatch_queue_t, void (^)(NSError *)))objc_msgSend)(
                req, sel_registerName("sendCommand:options:queue:completion:"), cmd, opts, q, ^(NSError *err) {
                    ok = (err == nil);
                    dispatch_semaphore_signal(sem);
                });
            dispatch_semaphore_wait(sem, dispatch_time(DISPATCH_TIME_NOW, 1500 * NSEC_PER_MSEC));
            emitJSON(@{ @"ok": @(ok) });
            return;
        }
    }
    // reserva: só envia globalmente se o cliente ativo for o mesmo
    if (fnClient && fnBundle && fnSend) {
        dispatch_semaphore_t sem = dispatch_semaphore_create(0);
        __block id active = nil;
        fnClient(q, ^(id c) { active = c; dispatch_semaphore_signal(sem); });
        dispatch_semaphore_wait(sem, dispatch_time(DISPATCH_TIME_NOW, 1200 * NSEC_PER_MSEC));
        if (active) {
            NSString *b = (__bridge NSString *)fnBundle(active) ?: @"";
            int p = fnPid ? fnPid(active) : 0;
            if ((wantPid > 0 && p == wantPid) || (wantBundle.length > 0 && [b isEqualToString:wantBundle])) {
                if (cmd == 24 && hasArg && fnElapsed) {
                    fnElapsed(argVal);
                    emitJSON(@{ @"ok": @YES });
                    return;
                }
                BOOL ok = fnSend(cmd, (__bridge CFDictionaryRef)opts);
                emitJSON(@{ @"ok": @(ok) });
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
