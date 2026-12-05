import type { NoerdModuleApi } from './runtime/registry'

/**
 * The core's contribution to the client registries: every screen view under
 * `views/` (`views/auth/login.vue` → `noerd::auth.login`), the field
 * components of the themes, the list cell renderers and the named core
 * icons (`components/ui/icons/PlusCircle.vue` → `noerd::icons.plus-circle`).
 */
export default function registerCore(api: NoerdModuleApi): void {
    api.views.registerGlob('noerd', import.meta.glob('./views/**/*.vue'))
    api.fields.registerGlob('noerd', import.meta.glob('./fields/**/*.vue'), 'fields')
    api.cells.registerGlob('noerd', import.meta.glob('./cells/**/*.vue'), 'cells')

    for (const [path, module] of Object.entries(import.meta.glob<{ default: object }>('./components/ui/icons/*.vue', { eager: true }))) {
        const pascal = path.slice(path.lastIndexOf('/') + 1).replace(/\.vue$/, '')
        const kebab = pascal.replace(/([a-z0-9])([A-Z])/g, '$1-$2').toLowerCase()
        api.icons.register(`noerd::icons.${kebab}`, module.default)
    }
}
