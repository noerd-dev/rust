import { describe, expect, it } from 'vitest'
import DeleteSaveBar from '../../resources/js/components/detail/DeleteSaveBar.vue'
import { makeScreen, mountInScreen } from './support/screen'

/**
 * The markup half of TenantDeletionTest's "delete button" case: the footer
 * offers the delete button (Blade `wire:key="delete-open"`) only while the
 * presented chrome shows it AND the object permission allows the delete — and
 * of ResourceGatewayTest's refused delete: the bar says why.
 */
const chrome = (overrides: Record<string, unknown>) => ({ page: { showDelete: true, showSave: true, canSave: true, canDelete: true, deleteLabel: 'Delete tenant', ...overrides } })

function deleteButtons(wrapper: ReturnType<typeof mountInScreen>) {
    return wrapper.findAll('button').filter((button) => button.text() === 'Delete tenant')
}

describe('delete-save bar of the tenant detail', () => {
    it('offers the delete button while the delete is allowed', () => {
        const wrapper = mountInScreen(DeleteSaveBar, {}, makeScreen({}, chrome({})))

        // The confirm button is always there (hidden); the open button is the second one.
        expect(deleteButtons(wrapper)).toHaveLength(2)
    })

    it('renders no delete button when the object permission denies it', () => {
        const wrapper = mountInScreen(DeleteSaveBar, {}, makeScreen({}, chrome({ canDelete: false })))

        expect(deleteButtons(wrapper)).toHaveLength(1)
        // Only the hidden confirm button (v-show) is left.
        expect((deleteButtons(wrapper)[0].element as HTMLElement).style.display).toBe('none')
    })

    it('says why the domain refused a delete (ResourceGatewayTest)', () => {
        const wrapper = mountInScreen(DeleteSaveBar, {}, makeScreen({}, chrome({}), { errors: { delete: ['The note is still in use.'] } }))

        const refusal = wrapper.find('[data-noerd-delete-refused]')
        expect(refusal.attributes('role')).toBe('alert')
        expect(refusal.text()).toBe('The note is still in use.')
    })
})
