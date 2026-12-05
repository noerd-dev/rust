import { createInertiaApp } from '@inertiajs/vue3'
import { followInertiaVersion } from './runtime/http'
import { createApp, h, type App, type Component, type DefineComponent } from 'vue'
import { useModalPanel } from '@noerd/modal-vue'
import { noerd, type NoerdModule } from './runtime/registry'
import { installModalHost } from './runtime/modal-host'
import registerCore from './noerd-module'
import ScreenPage from './pages/Screen.vue'

export interface CreateNoerdAppOptions {
    /** `import.meta.glob('…/resources/js/noerd-module.ts', { eager: true })` of every module. */
    modules?: Record<string, { default: NoerdModule }>
    /** Views of the host's own screens (app/Screens): `import.meta.glob('./views/**&#47;*.vue')`. */
    views?: Record<string, () => Promise<unknown>>
    /** Host pages besides the noerd screen page (`resources/js/pages/**.vue`). */
    pages?: Record<string, () => Promise<unknown>>
    /** Form themes of the host (`noerd:make-theme`): `import.meta.glob('./fields/themes/**&#47;*.vue')`. */
    themes?: Record<string, () => Promise<unknown>>
    /** A customised modal panel published by `noerd-modal:publish-panel`. */
    modalPanel?: Component
    /** Extra setup on the Vue app (plugins). */
    setup?: (app: App) => void
}

/**
 * Boot a noerd application: register the core and every module with the
 * client registries, then start Inertia. Every screen route renders the one
 * page `noerd/Screen`.
 */
export function createNoerdApp(options: CreateNoerdAppOptions = {}): Promise<void> {
    registerCore(noerd)

    for (const module of Object.values(options.modules ?? {})) {
        if (module.default && module.default !== registerCore) {
            module.default(noerd)
        }
    }

    noerd.views.registerGlob('', options.views ?? {})
    // Registered last under the core's keys, so a host element wins over a
    // built-in one of the same theme (`noerd::themes.default.input`).
    noerd.fields.registerGlob('noerd', options.themes ?? {}, 'fields')
    useModalPanel(options.modalPanel ?? null)

    return createInertiaApp({
        progress: { color: 'var(--color-brand-primary, #000)' },
        resolve: async (name: string) => {
            if (name === 'noerd/Screen') {
                return ScreenPage as unknown as DefineComponent
            }

            const pages = options.pages ?? {}
            const match = Object.keys(pages).find((path) => path.endsWith(`/${name}.vue`))

            if (!match) {
                throw new Error(`Unknown Inertia page [${name}].`)
            }

            return ((await pages[match]()) as { default: DefineComponent }).default
        },
        setup({ el, App, props, plugin }) {
            const app = createApp({ render: () => h(App, props) })
            app.use(plugin)
            followInertiaVersion()
            installModalHost(app)
            options.setup?.(app)
            app.mount(el!)
        },
    }) as Promise<void>
}
