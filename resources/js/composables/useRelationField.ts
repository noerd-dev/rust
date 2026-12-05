import { computed } from 'vue'
import { useScreen } from './useScreen'
import { useModal } from './useModal'
import { __ } from '../runtime/i18n'

/**
 * The shared behaviour of every relation field theme template (the screen
 * state of RelationFieldBase): open the picker list with the field's
 * selection context, open the related record, clear the value.
 */
export function useRelationField() {
    const screen = useScreen()
    const { modal } = useModal()
    const state = screen.state
    const props = computed(() => screen.props.value)

    /** The list the picker opens: the plain field's own, or the polymorphic field's chosen type. */
    const listComponent = computed<string | null>(() =>
        'activeListComponent' in props.value ? (props.value.activeListComponent ?? null) : (state.listComponent || null),
    )

    function openPicker(): void {
        if (!listComponent.value) {
            return
        }

        // A polymorphic picker never preselects: its record id belongs to no list.
        const id = 'activeListComponent' in props.value ? null : state.modelId || null

        modal(listComponent.value, {
            id,
            context: props.value.selectionContext ?? state.fieldName,
            listActionMethod: 'selectAction',
        })
    }

    /** The input click: an existing value opens its record, an empty one the picker. */
    function onInputClick(): void {
        if (state.displayTitle) {
            void screen.call('openDetail')
        } else if (!state.readonly) {
            openPicker()
        }
    }

    return {
        screen,
        state,
        props,
        listComponent,
        openPicker,
        onInputClick,
        clear: () => screen.call('clear'),
        label: computed(() => __(state.label ?? '')),
        selectedRelationType: computed({
            get: () => state.selectedRelationType ?? '',
            set: (value: string) => void screen.set('selectedRelationType', value, { live: true }),
        }),
        typeOptions: computed<Array<{ value: string; label: string }>>(() => props.value.typeOptions ?? []),
    }
}
