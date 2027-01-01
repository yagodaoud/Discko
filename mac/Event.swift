import AppKit

/// Talks to an app by process number. Addressing it by name, as AppleScript does, reopens the app if it is closing.
struct Remote {
    let pid: pid_t
    init?(_ app: NSRunningApplication?) { guard let app, !app.isTerminated else { return nil }; pid = app.processIdentifier }

    static func code(_ s: String) -> OSType { s.utf8.reduce(0) { $0 << 8 | OSType($1) } }
    static func word(_ c: OSType) -> String { String(decoding: [24, 16, 8, 0].map { UInt8(truncatingIfNeeded: c >> $0) }, as: UTF8.self) }
    private static func object(_ want: String, _ form: String, _ key: NSAppleEventDescriptor, of parent: NSAppleEventDescriptor?) -> NSAppleEventDescriptor {
        let r = NSAppleEventDescriptor.record()
        r.setDescriptor(.init(typeCode: code(want)), forKeyword: code("want")); r.setDescriptor(.init(enumCode: code(form)), forKeyword: code("form"))
        r.setDescriptor(key, forKeyword: code("seld")); r.setDescriptor(parent ?? .null(), forKeyword: code("from"))
        return r.coerce(toDescriptorType: code("obj ")) ?? r
    }
    static func property(_ p: String, of parent: NSAppleEventDescriptor? = nil) -> NSAppleEventDescriptor { object("prop", "prop", .init(typeCode: code(p)), of: parent) }
    static func first(_ kind: String, of parent: NSAppleEventDescriptor) -> NSAppleEventDescriptor { object(kind, "indx", .init(int32: 1), of: parent) }

    /// (answer, error)
    @discardableResult func send(_ group: String, _ verb: String, _ direct: NSAppleEventDescriptor? = nil, data: NSAppleEventDescriptor? = nil, context: String? = nil, wait: Double = 5) -> (NSAppleEventDescriptor?, Int) {
        let e = NSAppleEventDescriptor(eventClass: Self.code(group), eventID: Self.code(verb), targetDescriptor: .init(processIdentifier: pid), returnID: -1, transactionID: 0)
        if let direct { e.setParam(direct, forKeyword: Self.code("----")) }
        if let data { e.setParam(data, forKeyword: Self.code("data")) }
        if let context { e.setParam(.init(string: context), forKeyword: Self.code("cotx")) }
        do {
            let r = try e.sendEvent(options: .waitForReply, timeout: wait)
            if let n = r.paramDescriptor(forKeyword: Self.code("errn"))?.int32Value, n != 0 { return (nil, Int(n)) }
            return (r.paramDescriptor(forKeyword: Self.code("----")), 0)
        } catch { return (nil, (error as NSError).code) }
    }
    func get(_ o: NSAppleEventDescriptor, wait: Double = 5) -> (NSAppleEventDescriptor?, Int) { send("core", "getd", o, wait: wait) }
    func get(_ p: String, of parent: NSAppleEventDescriptor? = nil) -> NSAppleEventDescriptor? { get(Self.property(p, of: parent)).0 }
    func set(_ p: String, _ v: NSAppleEventDescriptor, of parent: NSAppleEventDescriptor? = nil) { send("core", "setd", Self.property(p, of: parent), data: v) }
}
