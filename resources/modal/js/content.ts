import { defineComponent, h, markRaw, onMounted, shallowRef, type Component, type PropType } from 'vue'
import type { ModalEntry } from './store'

type ViewModule = { default: Component } | Component
type ViewLoader = () => Promise<ViewModule>

/**
 * The content renderer of a host without its own: it mounts the Vue component
 * the modal names, looked up in an `import.meta.glob()` map by its path
 * (`AccountDetail` → `…/AccountDetail.vue`, `accounts/Edit` → `…/accounts/Edit.vue`),
 * and hands it the modal's arguments as props. It reports `ready` once the
 * component is loaded and `failed` (the modal is removed) when it is unknown
 * or fails to load.
 *
 *   const ModalContent = createModalContent(import.meta.glob('./modals/**\/*.vue'))
 *   <ModalStack :content="ModalContent" />
 */
export function createModalContent(views: Record<string, ViewLoader | ViewModule>): Component {
    return defineComponent({
        name: 'NoerdModalContent',
        props: {
            modal: { type: Object as PropType<ModalEntry>, required: true },
        },
        emits: ['ready', 'failed'],
        setup(props, { emit }) {
            const view = shallowRef<Component | null>(null)

            onMounted(async () => {
                const key = findView(views, props.modal.component)

                if (key === null) {
                    console.error(`[noerd-modal] no view for the modal component [${props.modal.component}]`)
                    emit('failed')

                    return
                }

                try {
                    const entry = views[key]
                    const loaded = typeof entry === 'function' ? await (entry as ViewLoader)() : entry
                    view.value = markRaw((loaded && typeof loaded === 'object' && 'default' in loaded ? loaded.default : loaded) as Component)
                    emit('ready')
                } catch (error) {
                    console.error(`[noerd-modal] the modal component [${props.modal.component}] failed to load`, error)
                    emit('failed')
                }
            })

            return () => (view.value ? h(view.value, { ...props.modal.arguments }) : null)
        },
    })
}

function findView(views: Record<string, unknown>, name: string): string | null {
    const normalized = name.replace(/\.vue$/, '').replace(/\./g, '/')

    return Object.keys(views).find((path) => path.endsWith(`/${normalized}.vue`) || path === `${normalized}.vue`) ?? null
}

