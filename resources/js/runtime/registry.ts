import { defineAsyncComponent, markRaw, type Component } from 'vue'

/**
 * The client-side registries — the counterparts of the server registries a
 * module contributes to:
 *
 * - views:  the Vue view of a screen (`noerd::list`, `customer::customer-detail`)
 * - fields: the Vue component of a field type, keyed by the type
 *           (`customerAddressCardRelation`) or by the server render target
 *           (`noerd::noerd-relation-field`, `noerd::components.forms.input-select`)
 * - cells:  list cell renderers (ListCellRendererRegistry keys)
 * - icons:  named icons (`customer::icons.app`) as Vue components
 */
class Registry {
    private entries = new Map<string, Component>()

    register(key: string, component: Component): void {
        this.entries.set(key, markRaw(component))
    }

    registerMany(map: Record<string, Component>): void {
        for (const [key, component] of Object.entries(map)) {
            this.register(key, component)
        }
    }

    /**
     * Register a folder of Vue files by convention: `views/auth/login.vue`
     * becomes `{prefix}::auth.login`, `views/list.vue` `{prefix}::list`.
     * Lazy globs (import.meta.glob of the folder) load on first use.
     */
    registerGlob(prefix: string, glob: Record<string, unknown>, base = 'views'): void {
        for (const [path, loader] of Object.entries(glob)) {
            const relative = path.slice(path.indexOf(`/${base}/`) + base.length + 2).replace(/\.vue$/, '')
            const name = relative.split('/').join('.')
            const key = prefix === '' ? name : `${prefix}::${name}`
            const component =
                typeof loader === 'function'
                    ? defineAsyncComponent(loader as () => Promise<{ default: Component }>)
                    : ((loader as { default: Component }).default ?? (loader as Component))

            this.register(key, component)
        }
    }

    get(key: string | null | undefined): Component | undefined {
        return key ? this.entries.get(key) : undefined
    }

    has(key: string | null | undefined): boolean {
        return !!key && this.entries.has(key)
    }

    keys(): string[] {
        return Array.from(this.entries.keys())
    }
}

export const views = new Registry()
export const fields = new Registry()
export const cells = new Registry()
export const icons = new Registry()

export interface NoerdModuleApi {
    views: Registry
    fields: Registry
    cells: Registry
    icons: Registry
}

export const noerd: NoerdModuleApi = { views, fields, cells, icons }

/**
 * The shape of a module's `resources/js/noerd-module.ts`.
 */
export type NoerdModule = (api: NoerdModuleApi) => void
